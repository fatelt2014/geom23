//! 本文件是 `01_geom23_sdk/gpu/src/gles/image.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../../test/geom23-gpu/src/gles/image__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::glslBody;

#[test]
fn comment_header_before_version_is_stripped() {
  // 资产前面写中文注释是常态；`#version` 必须是驱动看到的第一行。
  let source = "// 前言\n// `#version 310 es` 也不行\n#version 300 es\nvoid main() {}\n";
  let body = glslBody(source);
  assert!(body.starts_with("#version 300 es"), "裁完必须从 version 行开始");
  assert!(body.contains("void main"), "正文不能丢");
  assert!(!body.contains("前言"), "前言要裁掉");
}

#[test]
fn source_without_version_is_kept_as_is() {
  let source = "void main() {}\n";
  assert_eq!(glslBody(source), source);
}

#[test]
fn indented_version_line_still_counts() {
  let source = "\n\n   #version 300 es\nvoid main() {}\n";
  assert!(glslBody(source).starts_with("#version 300 es"));
}
