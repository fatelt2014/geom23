//! 本文件是 `01_geom23_sdk/gpu/src/backend.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/backend__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

fn vk() -> BackendCaps {
  BackendCaps::new(Backend::Vulkan, (1, 3, 0), 16384, 16)
    .withCompute(true)
    .withTimestamp(true)
}

fn gles() -> BackendCaps {
  BackendCaps::new(Backend::Gles, (3, 2, 0), 8192, 16).withCompute(true)
}

#[test]
fn prefers_vulkan_when_both_available() {
  let list = [gles(), vk()];
  let got = selectFrom(&list, None, &Requirements::default()).unwrap();
  assert_eq!(got, Backend::Vulkan);
}

#[test]
fn falls_back_to_gles() {
  let got = selectFrom(&[gles()], None, &Requirements::default()).unwrap();
  assert_eq!(got, Backend::Gles);
}

#[test]
fn honors_explicit_preference() {
  let list = [vk(), gles()];
  let got = selectFrom(&list, Some(Backend::Gles), &Requirements::default()).unwrap();
  assert_eq!(got, Backend::Gles);
}

#[test]
fn explicit_preference_that_is_missing_is_an_error() {
  let err = selectFrom(&[gles()], Some(Backend::Vulkan), &Requirements::default()).unwrap_err();
  assert_eq!(err, SelectError::PreferUnavailable(Backend::Vulkan));
}

#[test]
fn outdated_gles_is_rejected() {
  // GLES 3.0 没有 compute shader，按最低版本 3.1 判不合格。
  let old = BackendCaps::new(Backend::Gles, (3, 0, 0), 8192, 16);
  let err = selectFrom(&[old], None, &Requirements::default()).unwrap_err();
  assert!(matches!(
    err,
    SelectError::MissingCapability {
      backend: Backend::Gles,
      ..
    }
  ));
}

#[test]
fn requirements_can_push_to_gles() {
  // 要求 compute：Vulkan 与 GLES 3.1+ 都有，仍选 Vulkan。
  let list = [gles(), vk()];
  let req = Requirements {
    needCompute: true,
    ..Requirements::default()
  };
  assert_eq!(selectFrom(&list, None, &req).unwrap(), Backend::Vulkan);

  // 只要 GLES 且要求 timestamp：GLES 这份没开 timestamp，报能力不足。
  let req = Requirements {
    needTimestamp: true,
    ..Requirements::default()
  };
  let err = selectFrom(&[gles()], None, &req).unwrap_err();
  assert!(matches!(err, SelectError::MissingCapability { what, .. } if what.contains("timestamp")));
}

#[test]
fn name_round_trip() {
  assert_eq!(Backend::parse("Vulkan"), Some(Backend::Vulkan));
  assert_eq!(Backend::parse("gles"), Some(Backend::Gles));
  assert_eq!(Backend::parse("metal"), None);
  assert_eq!(Backend::Vulkan.to_string(), "vulkan");
}

#[test]
fn empty_list_is_reported_as_no_backend() {
  assert_eq!(
    selectFrom(&[], None, &Requirements::default()).unwrap_err(),
    SelectError::NoUsableBackend
  );
}
