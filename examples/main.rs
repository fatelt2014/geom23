use geom23::prelude::*;

fn main() -> Result<()> {
    geom23::app("我的第一个窗口", 900, 560)
        .background(Color::from_hex(0x12141A))
        .on_frame(|frame| {
            let (w, h) = frame.size();
            frame.rect(0.0, 0.0, w, 6.0, Color::from_hex(0x3D7EFF));
            frame.text_centered("hello, sdk", 40.0, Color::WHITE);
            Ok(())
        })
        .run()
}