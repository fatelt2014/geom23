// USD 符合性待核：未过契约 §21 三闸
//! 是什么：一次界面会话：宿主、输入、帧判定、脏区串成一个对象。
//! 参数和返回：会话的创建、逐帧步进与收尾。
//! 一般用法：案例只持有一个会话，按帧调步进。
//! 用在案例：所有 Windows 案例

use geom23_platform::event::Event;

use super::backend::{Host, Root};
use super::bridge::{FrameInput, FrameOutput};
use super::input_bridge::InputAccumulator;
use crate::frame::diff::{FrameMemo, Step};
use crate::frame::dirty::{DirtySet, Region};
use crate::model::snapshot::Version;
use crate::theme::Theme;

/// 一次 UI 会话（一个窗口一个）。
pub struct Session {
    host: Host,
    input: InputAccumulator,
    memo: FrameMemo,
    dirty: DirtySet,
    /// 模型版本号的**镜像**，不是权威。权威永远在「提交点」：egui 通路由本层收到
    /// 提交结果后 [`Session::bump_version`] 抄一次；自绘控件栈落地后由
    /// `frame::commit::FrameContext` 持有（见 `model::snapshot` 模块文档）。
    /// 两边同时活着就会各走各的——所以这里只读来判帧去重，不许自己造版本。
    version: Version,
    /// 已经画过多少帧。`0` 表示还没有第一帧（此时窗口尺寸可能仍是 0）。
    frames: u64,
}

impl Session {
    /// `scale` 是初始 DPI 缩放。之后由 `ScaleFactorChanged` 事件更新。
    pub fn new(scale: f32) -> Self {
        Self {
            host: Host::new(scale),
            input: InputAccumulator::new(scale),
            memo: FrameMemo::new(),
            dirty: DirtySet::FULL,
            version: Version::ZERO,
            frames: 0,
        }
    }

    pub fn theme(&self) -> &Theme {
        self.host.theme()
    }

    /// 换主题。会自动标脏（换主题要全画一遍）。
    pub fn set_theme(&mut self, theme: &Theme) {
        if self.host.theme() != theme {
            self.host.set_theme(theme);
            self.dirty.mark_all();
        }
    }

    /// 收一条平台事件。窗口循环收到什么就转给这里。
    pub fn push_event(&mut self, event: &Event) {
        self.input.push(event);
    }

    /// 标记一块区域变了（视图态改动、缓存失效都走这里）。
    pub fn mark(&mut self, region: Region) {
        self.dirty.mark(region);
    }

    /// 全部标脏（主题、DPI、字体加载完成）。
    pub fn mark_all(&mut self) {
        self.dirty.mark_all();
    }

    /// 持续渲染模式：播放、拖拽动画期间打开，暂停时关掉。
    pub fn set_continuous(&mut self, on: bool) {
        self.dirty.set_continuous(on);
    }

    /// 模型变了一版（提交点推进后调用）。
    ///
    /// 引擎开发工程师：**只有提交点能调**。这不是「让界面重新画一下」的入口——要重画用
    /// [`Session::mark`] / [`Session::mark_all`]。在提交点之外自增版本，会让
    /// `frame::commit::FrameContext` 与本层各持一份版本号，判帧与 diff 从此对不上。
    pub fn bump_version(&mut self) {
        self.version = self.version.next();
    }

    pub const fn version(&self) -> Version {
        self.version
    }

    /// 已经画过多少帧。
    pub const fn frames(&self) -> u64 {
        self.frames
    }

    /// 这一帧要不要画。`None` 表示继续休眠——此时**没有丢掉任何输入**。
    pub fn begin_frame(&mut self) -> Option<FrameInput> {
        let input = self.input.finish();
        let size = (
            input.screen_size[0].round().max(0.0) as u32,
            input.screen_size[1].round().max(0.0) as u32,
        );
        let mut step = self.memo.decide(self.version, self.input.input_seq(), size);
        // 三个标量都没变，但界面自己知道变了（滚动、展开、选中）——仍然要画。
        if step == Step::Skip && self.dirty.needs_frame() {
            step = Step::ReuseCache;
        }
        if !step.runs() {
            return None;
        }
        // 帧开始取走脏区：帧内新标记的算下一帧，见文件头。
        self.dirty.take();
        self.frames += 1;
        Some(input)
    }

    /// 建界面并拿回绘制结果。调用前必须先 `begin_frame` 拿到 `input`。
    pub fn paint(&mut self, input: FrameInput, build: impl FnOnce(&mut Root<'_>)) -> FrameOutput {
        let out = self.host.frame(input, build);
        if out.repaint_requested {
            // egui 自己要**立刻**再来一帧（动画、拖动中、字体图集刚上传）。
            // 是一次性的：标脏而不是打开连续渲染，否则一旦 egui 请求过一次，
            // 这个会话就再也睡不着了。
            self.dirty.mark_all();
        }
        out
    }

    /// 收尾。返回「还要不要再来一帧」。
    ///
    /// 窗口层拿它决定是继续跑循环还是回到消息等待。
    pub fn end_frame(&self) -> bool {
        self.dirty.needs_frame()
    }

    /// 上一次 `paint` 的两段耗时 `(排版, 三角形化)`，毫秒（见 `Host::last_split`）。
    pub fn split(&self) -> (f32, f32) {
        self.host.last_split()
    }

    /// 上一次 `paint` 里案例闭包自己花的时间，毫秒（含在「排版」里）。
    pub fn build_ms(&self) -> f32 {
        self.host.last_build_ms()
    }

    /// 丢弃全部输入与帧记忆（切窗口、重建交换链时用）。
    pub fn reset(&mut self) {
        self.input.reset();
        self.memo = FrameMemo::new();
        self.dirty = DirtySet::FULL;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_platform::window::Extent2D;

    /// 关掉动效，避免 egui 自己请求下一帧干扰判定。
    fn session() -> Session {
        let mut s = Session::new(1.0);
        let mut theme = Theme::dark();
        theme.anim_ms = 0;
        s.set_theme(&theme);
        s
    }

    fn paint(s: &mut Session, input: FrameInput) -> FrameOutput {
        s.paint(input, |root| {
            root.label("工程");
            root.button("确定");
        })
    }

    /// 把 egui 自己的开场请求（字体图集上传、首帧布局）跑完，直到会话开始休眠。
    ///
    /// 这些请求是 egui 的正常行为，不是我们判定错了；不先跑完，任何「应该休眠」的
    /// 断言都会撞在它们身上。
    fn settle(s: &mut Session) {
        for _ in 0..8 {
            match s.begin_frame() {
                Some(input) => {
                    paint(s, input);
                }
                None => return,
            }
        }
        panic!("界面没有在 8 帧内稳定下来");
    }

    fn resized(w: u32, h: u32) -> Event {
        Event::Resized(Extent2D::new(w, h))
    }

    #[test]
    fn first_frame_always_paints_then_goes_to_sleep() {
        let mut s = session();
        s.push_event(&resized(800, 600));
        let input = s.begin_frame().expect("第一帧必须画");
        let out = paint(&mut s, input);
        assert_eq!(s.frames(), 1);
        assert!(!out.meshes.is_empty());

        settle(&mut s);
        // 什么也没发生：休眠，且不再推进帧计数。
        let frames = s.frames();
        assert!(s.begin_frame().is_none());
        assert_eq!(s.frames(), frames);
        assert!(!s.end_frame());
    }

    #[test]
    fn dirty_region_forces_a_frame_without_model_change() {
        let mut s = session();
        s.push_event(&resized(800, 600));
        let input = s.begin_frame().unwrap();
        paint(&mut s, input);
        settle(&mut s);

        // 只改视图态（比如滚动了一下）：版本没变、没有新输入，也必须画。
        s.mark(Region::Layers);
        let input = s.begin_frame().expect("脏区非空必须画");
        paint(&mut s, input);
        settle(&mut s);
        assert!(s.begin_frame().is_none(), "脏区已被取走");
    }

    #[test]
    fn region_marked_during_paint_waits_for_next_frame() {
        let mut s = session();
        s.push_event(&resized(800, 600));
        let input = s.begin_frame().unwrap();
        paint(&mut s, input);
        settle(&mut s);
        // 帧内标记：下一帧生效，不会被这次绘制吃掉。
        s.mark(Region::Timeline);
        assert!(s.begin_frame().is_some());
    }

    #[test]
    fn model_version_bump_requests_a_frame() {
        let mut s = session();
        s.push_event(&resized(800, 600));
        let input = s.begin_frame().unwrap();
        paint(&mut s, input);
        settle(&mut s);

        s.bump_version();
        assert_eq!(s.version(), Version::new(1));
        assert!(s.begin_frame().is_some());
    }

    #[test]
    fn continuous_mode_keeps_painting_until_switched_off() {
        let mut s = session();
        s.push_event(&resized(400, 300));
        let input = s.begin_frame().unwrap();
        paint(&mut s, input);
        settle(&mut s);

        s.set_continuous(true);
        for _ in 0..3 {
            let input = s.begin_frame().expect("播放中每帧都要画");
            paint(&mut s, input);
            assert!(s.end_frame(), "连续模式下必须继续要帧");
        }

        s.set_continuous(false);
        // 关掉之后再把这一帧画完就应该停。
        if let Some(input) = s.begin_frame() {
            paint(&mut s, input);
        }
        assert!(!s.end_frame());
        assert!(s.begin_frame().is_none());
    }

    #[test]
    fn input_always_reaches_the_painter() {
        let mut s = session();
        s.push_event(&resized(800, 600));
        let input = s.begin_frame().unwrap();
        paint(&mut s, input);
        settle(&mut s);

        s.push_event(&Event::Mouse(geom23_platform::event::MouseEvent::moved(
            10.0, 10.0, 1.0, 1.0,
        )));
        let input = s.begin_frame().expect("有输入必须画");
        assert_eq!(input.events.len(), 1, "输入不能被判帧吞掉");
    }

    #[test]
    fn theme_change_repaints_everything() {
        let mut s = session();
        s.push_event(&resized(800, 600));
        let input = s.begin_frame().unwrap();
        paint(&mut s, input);
        settle(&mut s);

        let mut light = Theme::light();
        light.anim_ms = 0;
        s.set_theme(&light);
        let input = s.begin_frame().expect("换主题必须重画");
        paint(&mut s, input);
        assert_eq!(s.theme(), &light);
    }

    #[test]
    fn reset_makes_the_next_frame_full() {
        let mut s = session();
        s.push_event(&resized(800, 600));
        let input = s.begin_frame().unwrap();
        paint(&mut s, input);
        settle(&mut s);
        s.reset();
        assert!(s.begin_frame().is_some(), "重建后第一帧必须全画");
    }
}
