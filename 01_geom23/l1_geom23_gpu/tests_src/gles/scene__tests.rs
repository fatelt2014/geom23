//! 本文件是 `01_geom23_sdk/gpu/src/gles/scene.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../../test/geom23-gpu/src/gles/scene__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

/// 计数公式必须与 `draw` 循环里的自增同口径：每实例 1 次实例块子数据、灯表 1 次/帧、1 次 draw。
#[test]
fn submit_counts_match_per_instance_loop() {
  assert_eq!(
    submitCalls(0),
    SceneSubmitCounters {
      uniformCalls: 0,
      drawCalls: 0
    }
  );
  let c = submitCalls(245);
  assert_eq!(c.drawCalls, 245 * DRAW_CALLS_PER_INSTANCE);
  // 实例块子数据 245 次 + 灯表整表 1 次/帧。
  assert_eq!(c.uniformCalls, 245 * UBO_SUBDATA_PER_INSTANCE + UBO_SUBDATA_PER_FRAME);
  assert_eq!(c.uniformCalls, 246);
  assert_eq!(c.drawCalls, 245);
}

#[test]
fn instance_block_is_288_bytes_and_roundtrips_le() {
  assert_eq!(INSTANCE_BLOCK_BYTES, 288);
  let b = InstanceBlock {
    mvp: [1.0; 16],
    light: [2.0, 3.0, 4.0, 5.0],
    base: [6.0; 4],
    params: [7.0; 4],
    extra: [8.0; 4],
    anim: [9.0; 4],
    model: [[10.0; 4], [11.0; 4], [12.0; 4]],
    nmat: [[13.0; 4], [14.0; 4], [15.0; 4]],
    sky: [21.0, 22.0, 23.0, 24.0],
    spec: [25.0, 26.0, 27.0, 1.0],
    emissive: [31.0, 32.0, 33.0, 1.0],
  };
  let mut bytes = [0u8; INSTANCE_BLOCK_BYTES];
  b.writeLe(&mut bytes);
  // 小端首字节：1.0f32 = 0x3f800000。
  assert_eq!(&bytes[0..4], &[0x00, 0x00, 0x80, 0x3f]);
  // anim 末分量 9.0f32 = 0x41100000 → 偏移 140..144。
  assert_eq!(&bytes[140..144], &[0x00, 0x00, 0x10, 0x41]);
  // model 第 0 行末字 10.0f32 = 0x41200000 → 156..160；nmat 末行末字 15.0f32 → 236..240。
  assert_eq!(&bytes[156..160], &[0x00, 0x00, 0x20, 0x41]);
  assert_eq!(&bytes[236..240], &[0x00, 0x00, 0x70, 0x41]);
  // sky.rgb 21.0f32 = 0x41A80000 → 240..244；spec.a 1.0 → 268..272；emissive.r 31.0f32 = 0x41F80000 → 272..276。
  assert_eq!(&bytes[240..244], &[0x00, 0x00, 0xA8, 0x41]);
  assert_eq!(&bytes[268..272], &[0x00, 0x00, 0x80, 0x3F]);
  assert_eq!(&bytes[272..276], &[0x00, 0x00, 0xF8, 0x41]);
}

#[test]
fn ubo_frame_uploads_one_block_per_instance_and_replaces_uniform_loop() {
  let (bytes, ops) = uboFramePlan(245);
  // 实例块 245 × 288 + 灯表整表 800（16 表头 + 8 槽 × 80 + 9 × 16 环境球谐）。
  assert_eq!(bytes, 245 * INSTANCE_BLOCK_BYTES + LIGHT_UBO_BYTES);
  assert_eq!(bytes, 245 * 288 + 800);
  // 每帧只有缓冲子数据上传（实例块逐实例 + 灯表整表），不再是逐实例 uniform 直传。
  assert_eq!(ops, vec![GlesCall::BufferSubData]);
  assert_eq!(submitCalls(245).uniformCalls, 246);
}

#[test]
fn ubo_and_vao_setup_sequences_cover_required_gl_calls() {
  let ubo = uboSetupCalls();
  for need in [
    GlesCall::GenBuffers,
    GlesCall::GetUniformBlockIndex,
    GlesCall::UniformBlockBinding,
    GlesCall::BindBufferBase,
    GlesCall::BufferData,
  ] {
    assert!(ubo.contains(&need), "UBO 建立缺 {need:?}");
  }
  let vao = vaoSetupCalls();
  assert_eq!(vao.first(), Some(&GlesCall::GenVertexArrays));
  assert_eq!(vao.get(1), Some(&GlesCall::BindVertexArray));
  assert_eq!(
    vao.iter().filter(|c| **c == GlesCall::EnableVertexAttribArray).count(),
    2
  );
  assert_eq!(vao.iter().filter(|c| **c == GlesCall::VertexAttribPointer).count(), 2);
}

/// 真实上传字节按交错顶点（32B）+ `u32` 下标实算，不许写 0 假账。
#[test]
fn geometry_upload_bytes_counts_interleaved_vertices_and_indices() {
  // 3 顶点 = 96B，3 下标 = 12B，合计 108B。
  assert_eq!(geometryUploadBytes(3, 3), 108);
  assert_eq!(geometryUploadBytes(0, 0), 0);
  // 139k 顶点量级（探针/演示场景）：顶点 4_448_000B + 下标。
  assert_eq!(geometryUploadBytes(139_000, 245 * 3), 139_000 * 32 + 245 * 3 * 4);
}

/// 键不变（同一摊平分配 / 同一显式几何键）才跳过重灌。
#[test]
fn mesh_identity_skips_reupload_only_when_key_and_allocation_match() {
  let pos = [[0.0f32; 3]; 1];
  let nrm = [[0.0f32; 3]; 1];
  let idx = [0u32; 3];
  let mesh = SceneMesh {
    positions: &pos,
    normals: &nrm,
    uvs: &[],
    indices: &idx,
  };
  let a = MeshIdentity::of(&mesh, None);
  let b = MeshIdentity::of(&mesh, None);
  assert_eq!(a, b, "同一 Vec 分配、无显式键：身份相同，不重灌");

  // 显式 render 几何键变化：即便地址复用（原地改内容），也必须重灌。
  let key_old = MeshIdentity::of(&mesh, Some(100));
  let key_new = MeshIdentity::of(&mesh, Some(101));
  assert_ne!(key_old, key_new, "几何键变了必须重灌，不能只看指针");

  // 指针/长度任一变化（render 重建 Shape）：身份不同。
  let pos2 = [[0.0f32; 3]; 2];
  let mesh2 = SceneMesh {
    positions: &pos2,
    normals: &nrm,
    uvs: &[],
    indices: &idx,
  };
  let c = MeshIdentity::of(&mesh2, None);
  assert_ne!(a, c, "顶点切片长度/地址变化必须重灌");
}
