//! 本文件是 `01_geom23_sdk/gpu/src/shader.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/shader__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

/// SPIR-V 头与「指令字数之和 = 总字数」是唯一能离线自证的完整性检查：
/// 手写二进制没有编译器兜底，这两条不过就是驱动崩溃。
#[test]
fn spirv_assets_are_well_formed() {
  for (name, bytes) in [
    ("triangle.vert.spv", TRIANGLE_VERTEX_SPV),
    ("triangle.frag.spv", TRIANGLE_FRAGMENT_SPV),
    ("scene.vert.spv", SCENE_VERTEX_SPV),
    ("scene.frag.spv", SCENE_FRAGMENT_SPV),
    ("sky.vert.spv", SKY_VERTEX_SPV),
    ("sky.frag.spv", SKY_FRAGMENT_SPV),
    ("compute/gradient.spv", COMPUTE_GRADIENT_SPV),
    ("compute/anim_eval.spv", COMPUTE_ANIM_EVAL_SPV),
    ("raytrace/raytrace_v2.spv", RAYTRACE_V2_SPV),
  ] {
    assert_eq!(bytes.len() % 4, 0, "{name} 长度必须是 4 的倍数");
    assert_eq!(
      u32::from_le_bytes(bytes[0..4].try_into().unwrap()),
      0x0723_0203,
      "{name} magic 不是 SPIR-V"
    );
    let words: Vec<u32> = bytes
      .chunks_exact(4)
      .map(|w| u32::from_le_bytes(w.try_into().unwrap()))
      .collect();
    let mut cursor = 5usize;
    let mut count = 0usize;
    while cursor < words.len() {
      let wc = (words[cursor] >> 16) as usize;
      assert!(wc >= 1, "{name} 第 {cursor} 字指令字数非法");
      cursor += wc;
      count += 1;
    }
    assert_eq!(cursor, words.len(), "{name} 指令字数之和对不上总字数");
    assert!(count > 0, "{name} 一条指令都没有");
    assert_eq!(words[3] as usize > 0, true, "{name} bound 必须 > 0");
  }
}

#[test]
fn raytrace_v2_gles_source_is_es3() {
    assert!(
        RAYTRACE_V2_GLES.starts_with("#version 300 es"),
        "compute 降噪 / 光追 GLES 回退源码须为 ES 3.0"
    );
    assert!(RAYTRACE_V2_GLES.contains("precision highp float"));
}
