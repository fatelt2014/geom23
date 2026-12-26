//! 帧标记来源：测外部应用的 FPS / 帧耗时，不挂钩子、不注入进程，只数「帧标记」。
//!
//! 三种来源，语义相同——**收到一次标记 = 被测应用画完一帧**：
//! - [`Source::Port`]：UDP 监听 `127.0.0.1:port`，一个数据报一帧（应用侧一行 `send_to(b"f")` 即可）；
//! - [`Source::Stdin`]：标准输入，每行一帧（管道喂进来，或手工敲一行回车算一帧）；
//! - [`Source::Demo`]：内置节拍器，自检工具本身用（`--demo [--fps HZ]`）。
//!
//! 计数只有一个口 [`FrameTally`]：帧源线程只加数，采样循环每窗口 `take()` 取走并清零。

use std::io::BufRead;
use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

/// 帧标记来源。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    /// UDP 监听 `127.0.0.1:port`（`0` = 系统分配，仅供测试 / 自检）。
    Port(u16),
    /// 标准输入，每行一帧。
    Stdin,
    /// 内置节拍器，按给定帧率打标记。
    Demo(f64),
}

/// 帧计数：帧源线程加数，采样循环取走并清零。
pub struct FrameTally {
    marks: AtomicU64,
}

impl FrameTally {
    /// 起一个归零的计数器。
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            marks: AtomicU64::new(0),
        })
    }

    /// 记一帧。
    pub fn mark(&self) {
        self.marks.fetch_add(1, Ordering::Relaxed);
    }

    /// 取走自上次取走以来收到的帧数，并清零。
    pub fn take(&self) -> u64 {
        self.marks.swap(0, Ordering::Relaxed)
    }
}

/// 已启动的帧源句柄。
pub struct RunningSource {
    /// 帧计数器。
    pub tally: Arc<FrameTally>,
    /// 来源已结束（stdin 读到 EOF 置位；UDP / 演示源不会置位）。
    pub ended: Arc<AtomicBool>,
    /// 给人看的一句话说明（打表用）。
    pub label: String,
    /// UDP 源实际监听的端口（`Source::Port(0)` 时由系统分配）；其余来源为 `None`。
    pub bound_port: Option<u16>,
}

/// 起帧源（线程在后台跑，主循环退出时随进程结束；`stop` 置位后干净退出）。
pub fn start(source: Source, stop: Arc<AtomicBool>) -> Result<RunningSource, String> {
    let tally = FrameTally::new();
    let ended = Arc::new(AtomicBool::new(false));
    let mut bound_port = None;

    let label = match source {
        Source::Port(port) => {
            let socket = UdpSocket::bind(("127.0.0.1", port))
                .map_err(|e| format!("帧源绑定 127.0.0.1:{port} 失败：{e}"))?;
            let actual = socket
                .local_addr()
                .map_err(|e| format!("帧源读不到监听地址：{e}"))?
                .port();
            bound_port = Some(actual);
            // 读超时让线程能周期性看一眼 stop；超时不是错误，下一轮继续收。
            let _ = socket.set_read_timeout(Some(Duration::from_millis(100)));
            let counter = Arc::clone(&tally);
            thread::spawn(move || {
                let mut buf = [0u8; 64];
                while !stop.load(Ordering::Relaxed) {
                    if socket.recv_from(&mut buf).is_ok() {
                        counter.mark();
                    }
                }
            });
            // 具体端口由 [`RunningSource::bound_port`] 给出（`0` 时是系统分配的）。
            "UDP 127.0.0.1（一个数据报 = 一帧）".to_string()
        }
        Source::Stdin => {
            let counter = Arc::clone(&tally);
            let done = Arc::clone(&ended);
            thread::spawn(move || {
                let stdin = std::io::stdin();
                for line in stdin.lock().lines() {
                    match line {
                        Ok(text) => {
                            if !text.trim().is_empty() {
                                counter.mark();
                            }
                        }
                        Err(_) => break,
                    }
                }
                done.store(true, Ordering::Relaxed);
            });
            "stdin（每行 = 一帧）".to_string()
        }
        Source::Demo(hz) => {
            let hz = if hz.is_finite() && hz > 0.0 { hz } else { 60.0 };
            let counter = Arc::clone(&tally);
            thread::spawn(move || {
                let period = Duration::from_secs_f64(1.0 / hz);
                let mut next = Instant::now() + period;
                while !stop.load(Ordering::Relaxed) {
                    let now = Instant::now();
                    if now >= next {
                        counter.mark();
                        next += period;
                        if next < now {
                            // 落后太多不补发（补发会把帧率刷成虚高），从现在重新起算。
                            next = now + period;
                        }
                    } else {
                        let remain = next - now;
                        if remain > Duration::from_millis(2) {
                            thread::sleep(remain - Duration::from_millis(1));
                        } else {
                            // 最后 1–2 ms 自旋，保证节拍不被 sleep 的 1 ms 粒度拉偏。
                            std::hint::spin_loop();
                        }
                    }
                }
            });
            format!("demo 节拍器 {hz:.0} fps")
        }
    };

    Ok(RunningSource {
        tally,
        ended,
        label,
        bound_port,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn take_returns_marks_since_last_take_and_resets() {
        let tally = FrameTally::new();
        assert_eq!(tally.take(), 0);
        tally.mark();
        tally.mark();
        tally.mark();
        assert_eq!(tally.take(), 3);
        assert_eq!(tally.take(), 0, "取走即清零");
        tally.mark();
        assert_eq!(tally.take(), 1);
    }

    #[test]
    fn udp_source_counts_each_datagram() {
        let stop = Arc::new(AtomicBool::new(false));
        let running = start(Source::Port(0), Arc::clone(&stop)).expect("起 UDP 源");
        let port = running.bound_port.expect("要报出实际端口");
        let sender = UdpSocket::bind(("127.0.0.1", 0)).expect("起发送端");
        for _ in 0..3 {
            sender
                .send_to(b"frame", ("127.0.0.1", port))
                .expect("发一帧");
        }
        let mut got = 0;
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            got += running.tally.take();
            if got >= 3 {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        stop.store(true, Ordering::Relaxed);
        assert_eq!(got, 3, "三个数据报 = 三帧");
        assert!(!running.ended.load(Ordering::Relaxed), "UDP 源没有「结束」");
    }

    #[test]
    fn udp_source_rejects_a_port_already_in_use() {
        let busy = UdpSocket::bind(("127.0.0.1", 0)).expect("占一个端口");
        let port = busy.local_addr().expect("地址").port();
        let stop = Arc::new(AtomicBool::new(false));
        let err = start(Source::Port(port), stop).err().expect("撞端口要报错");
        assert!(err.contains("绑定"), "错误里要说清绑定失败：{err}");
    }

    #[test]
    fn demo_source_paces_marks_near_the_requested_rate() {
        let stop = Arc::new(AtomicBool::new(false));
        let running = start(Source::Demo(60.0), Arc::clone(&stop)).expect("起演示源");
        thread::sleep(Duration::from_millis(500));
        stop.store(true, Ordering::Relaxed);
        let frames = running.tally.take();
        // 0.5 s × 60 Hz ≈ 30 帧；留宽（20..=45），不把调度抖动算成缺陷。
        assert!(
            (20..=45).contains(&frames),
            "0.5 秒 60 fps 应约 30 帧，实测 {frames}"
        );
    }
}
