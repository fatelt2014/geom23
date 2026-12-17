// USD 符合性待核：未过契约 §21 三闸
//! # hello，SDK
//!
//! 是什么：**门面案例**——只用 `geom23::prelude`，不开渲染器、不碰 GPU、不写面板，
//!   验证「一个新手打开仓库，五行代码能开窗画字」这条通路仍然通。
//! 参数和返回：`main() -> Result<()>`；窗口 1280×720，居中一行文字。
//! 一般用法：`cargo run --example hello_sdk --release`；
//!   `GEOM23_FRAMES=N` 让它画满 N 帧自动退出（CI 冒烟用），默认手动关窗。
//! 用在案例：门面自检（`01_需求与目标` §M1 的第一条验收）。

use geom23::prelude::*;

fn main() -> Result<()> {
    // 帧数上限走环境变量：CI 用它代替外部计时器杀进程，交互时留空即不限。
    let frames = std::env::var("GEOM23_FRAMES")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(0);

    geom23::app("geom23 — hello_sdk", 1280, 720)
        .background(Color::from_hex(0x12141A))
        .max_frames(frames)
        .on_frame(|frame| {
            frame.text_centered("hello, sdk", 40.0, Color::WHITE);
            Ok(())
        })
        .run()
}
