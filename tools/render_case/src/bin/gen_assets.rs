// USD 符合性待核：未过契约 §21 三闸
//! 是什么：资产生成入口——把程序化网格与 PPM 贴图写回**渲染器**的 `assets/`。
//!
//! 用法：`cargo run -p geom23-render-case --bin gen_assets`
//!
//! 为什么写到 `03_geom23_demo/demo_render/assets/`：那份目录是渲染器的**输入资产**
//! （`raytrace_v2::assets::embedded_textures` 编译期 `include_bytes!` 嵌入）。
//! 生成器搬出渲染器，资产留在渲染器——一个是「怎么造」，一个是「造好的东西」。

#[path = "../gen.rs"]
mod gen_assets;

use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../03_geom23_demo/demo_render/assets");
    match gen_assets::generate_all(&dir) {
        Ok(n) => println!("生成 {n} 个资产到 {}", dir.display()),
        Err(e) => {
            eprintln!("资产生成失败：{e}");
            std::process::exit(1);
        }
    }
}
