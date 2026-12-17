// USD 符合性待核：未过契约 §21 三闸
//! 是什么：流式加载器——按「每帧字节预算」从磁盘逐块读 + 解码网格，不阻塞主线程。
//! 参数和返回：`Streamer::open(path, 预算字节)` → 流；`poll()` 推进一次 → 本次完成的块数；`take_ready()` 取走已就绪网格。
//! 一般用法：进场景时 `open` 一次，每帧 `poll()`，拿到的网格逐块塞进场景；`progress()` 给加载条。
//! 用在案例：暂无（案例网格 1 万面现算 <1 ms）；大场景按 1–4 MB/帧预算
//! 公式：预算约束是「单次 poll 读取字节 ≤ budget」，且**至少完成一块**（否则小预算永远推不动）
//! 核心思想：**流式的单位是「一块完整可解码的资产」，不是「一段字节」**——块边界必须由清单钉死，不能靠猜

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use super::compress::{self, PackEntry};
use super::mesh::Mesh;

/// 流式加载器：持一个文件句柄 + 清单 + 字节预算。
pub struct Streamer {
    file: File,
    entries: Vec<PackEntry>,
    cursor: usize,
    budget: usize,
    /// 已解出、等上层取走的块。
    ready: Vec<(u64, Mesh)>,
    /// 解码失败的块（记 id，不重试：坏数据重试也是坏）。
    failed: Vec<u64>,
    /// 已读字节数（进度条用）。
    read_bytes: usize,
    /// 文件里负载总字节数。
    total_bytes: usize,
}

impl Streamer {
    /// 打开一个 `compress::pack` 生成的文件；预算 ≤ 0 时按 1 MB 处理。
    pub fn open(path: impl AsRef<Path>, budget_bytes_per_poll: usize) -> std::io::Result<Self> {
        let mut file = File::open(path)?;
        let mut head = [0u8; 4];
        file.read_exact(&mut head)?;
        let n = u32::from_le_bytes(head) as usize;
        if n == 0 || n > 1 << 20 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "清单条数为 0 或过大",
            ));
        }
        let mut table = vec![0u8; n * 20];
        file.read_exact(&mut table)?;
        let mut entries = Vec::with_capacity(n);
        for i in 0..n {
            let s = &table[i * 20..i * 20 + 20];
            entries.push(PackEntry {
                id: u64::from_le_bytes(s[0..8].try_into().unwrap()),
                offset: u64::from_le_bytes(s[8..16].try_into().unwrap()),
                len: u32::from_le_bytes(s[16..20].try_into().unwrap()),
            });
        }
        let total = entries.iter().map(|e| e.len as usize).sum();
        Ok(Self {
            file,
            entries,
            cursor: 0,
            budget: budget_bytes_per_poll.max(1),
            ready: Vec::new(),
            failed: Vec::new(),
            read_bytes: 0,
            total_bytes: total,
        })
    }

    /// 还剩几块没读。
    pub fn remaining(&self) -> usize {
        self.entries.len().saturating_sub(self.cursor)
    }

    /// 进度 0..=1（按字节）。
    pub fn progress(&self) -> f32 {
        if self.total_bytes == 0 {
            return 1.0;
        }
        (self.read_bytes as f32 / self.total_bytes as f32).clamp(0.0, 1.0)
    }

    /// 是否全部读完（不含「已就绪但没被取走」）。
    pub fn is_done(&self) -> bool {
        self.cursor >= self.entries.len()
    }

    /// 解码失败的块 id。
    pub fn failed(&self) -> &[u64] {
        &self.failed
    }

    /// 推进一次：按预算读若干块并解码，返回**本次完成**的块数。
    ///
    /// 保证：只要还有剩余块，本次至少读一块——否则预算比块还小时会永远卡在同一块。
    pub fn poll(&mut self) -> usize {
        let mut done = 0;
        let mut used = 0usize;
        while self.cursor < self.entries.len() {
            let e = self.entries[self.cursor];
            if done > 0 && used + e.len as usize > self.budget {
                break;
            }
            let mut buf = vec![0u8; e.len as usize];
            if self.file.seek(SeekFrom::Start(e.offset)).is_err()
                || self.file.read_exact(&mut buf).is_err()
            {
                self.failed.push(e.id);
            } else {
                self.read_bytes += buf.len();
                used += buf.len();
                match compress::decode(&buf) {
                    Some(mesh) => self.ready.push((e.id, mesh)),
                    None => self.failed.push(e.id),
                }
            }
            self.cursor += 1;
            done += 1;
        }
        done
    }

    /// 取走所有已就绪的网格（取走后流不再持有它们）。
    pub fn take_ready(&mut self) -> Vec<(u64, Mesh)> {
        std::mem::take(&mut self.ready)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::ops::sphere::uv_sphere_with as uv_sphere;

    fn temp_path(name: &str) -> std::path::PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("geom23_stream_{name}.bin"));
        p
    }

    #[test]
    fn streams_all_chunks_under_budget() {
        let a = uv_sphere(24, 16);
        let b = uv_sphere(8, 6);
        let c = uv_sphere(12, 9);
        let path = temp_path("all");
        std::fs::write(&path, compress::pack(&[(1, &a), (2, &b), (3, &c)])).unwrap();

        // 预算故意设得比单块小：验证「至少完成一块」的保证。
        let mut s = Streamer::open(&path, 256).expect("能打开");
        assert_eq!(s.remaining(), 3);
        let mut got: Vec<(u64, usize)> = Vec::new();
        let mut polls = 0;
        while !s.is_done() {
            s.poll();
            polls += 1;
            for (id, m) in s.take_ready() {
                got.push((id, m.indices().len() / 3));
            }
            assert!(polls < 100, "不该无限推不动");
        }
        got.extend(s.take_ready().into_iter().map(|(id, m)| (id, m.indices().len() / 3)));
        assert_eq!(got.len(), 3);
        assert_eq!(got[0], (1, a.indices().len() / 3));
        assert_eq!(got[1], (2, b.indices().len() / 3));
        assert_eq!(got[2], (3, c.indices().len() / 3));
        assert!((s.progress() - 1.0).abs() < 1e-6);
        assert!(s.failed().is_empty());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn big_budget_finishes_in_one_poll() {
        let a = uv_sphere(8, 6);
        let path = temp_path("big");
        std::fs::write(&path, compress::pack(&[(5, &a)])).unwrap();
        let mut s = Streamer::open(&path, 1 << 24).unwrap();
        assert_eq!(s.poll(), 1);
        assert!(s.is_done());
        assert_eq!(s.take_ready().len(), 1);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn missing_file_is_an_error() {
        assert!(Streamer::open(temp_path("does_not_exist_xyz"), 1024).is_err());
    }
}
