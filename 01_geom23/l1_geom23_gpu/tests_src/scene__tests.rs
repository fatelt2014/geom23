//! 本文件是 `01_geom23_sdk/gpu/src/scene.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/scene__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

fn tiny_mesh() -> ([[f32; 3]; 3], [[f32; 3]; 3], [u32; 3]) {
  (
    [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
    [[0.0, 0.0, 1.0]; 3],
    [0, 1, 2],
  )
}

/// 灯槽 80 B、表头 16 B、末尾 9 × 16 B 环境球谐：这些数是 `scene.vert` 里 `Lights` 块的字节口径。
#[test]
fn light_table_bytes_are_the_shader_block() {
  let slot = GpuLight {
    placeKind: [1.0, 2.0, 3.0, LIGHT_KIND_SPHERE],
    colorInt: [0.25, 0.5, 0.75, 2.0],
    axisNum: [0.0, -1.0, 0.0, 4.0],
    coneFlags: [0.5, 0.9, 0.0, 0.0],
    diffuseSpecular: [1.0, 1.0, 0.0, 0.0],
  };
  let table = LightTable::fromSlots(&[slot]);
  let bytes = table.bytes();
  assert_eq!(bytes.len(), LightTable::BYTE_SIZE);
  assert_eq!(LightTable::BYTE_SIZE, 16 + LIGHT_SLOT_BYTES * LIGHT_CAP + 9 * 16);
  // 表头：盏数写成 f32。
  assert_eq!(&bytes[0..4], &1.0f32.to_le_bytes());
  // 第 0 槽：placeKind 16..32、colorInt 32..48、axisNum 48..64、cone 64..80、
  // diffuseSpecular 80..96（第 5 个 vec4，USD `inputs:diffuse`/`inputs:specular`）。
  assert_eq!(&bytes[16..20], &1.0f32.to_le_bytes());
  assert_eq!(&bytes[28..32], &LIGHT_KIND_SPHERE.to_le_bytes());
  assert_eq!(&bytes[32..36], &0.25f32.to_le_bytes());
  assert_eq!(&bytes[44..48], &2.0f32.to_le_bytes());
  assert_eq!(&bytes[60..64], &4.0f32.to_le_bytes());
  assert_eq!(&bytes[64..68], &0.5f32.to_le_bytes());
  assert_eq!(&bytes[80..84], &1.0f32.to_le_bytes());
  // 空槽全零：着色器读到 intensity = 0 的死槽，不贡献任何亮度。
  assert_eq!(
    bytes[96..656].iter().filter(|b| **b != 0).count(),
    0,
    "槽 1..7 全零（灯槽 80 B，槽 1 从 96 起，末尾在 656）"
  );
  // 环境球谐块：没喂 `setEnvSh` 时开关位与 9 × 16 B 全零。
  assert_eq!(&bytes[4..8], &0.0f32.to_le_bytes());
  assert_eq!(bytes[656..800].iter().filter(|b| **b != 0).count(), 0, "环境球谐块全零");
}

/// 喂了环境球谐系数：开关位写 1，9 个 RGB 依次落在 656 起的块里。
#[test]
fn env_sh_flag_and_coefficients_land_in_the_tail_block() {
  let mut table = LightTable::new();
  let mut coeffs = [[0.0f32; 3]; 9];
  coeffs[0] = [0.5, 0.25, 0.125];
  coeffs[8] = [0.75, 0.5, 0.25];
  table.setEnvSh(coeffs);
  let bytes = table.bytes();
  assert_eq!(&bytes[4..8], &1.0f32.to_le_bytes(), "开关位 = 1");
  assert_eq!(&bytes[656..660], &0.5f32.to_le_bytes());
  assert_eq!(&bytes[664..668], &0.125f32.to_le_bytes(), "每个系数占 16 B：r@+0、g@+4、b@+8");
  // 第 9 个系数从 656 + 8 × 16 = 784 起。
  assert_eq!(&bytes[784..788], &0.75f32.to_le_bytes());
  assert_eq!(&bytes[792..796], &0.25f32.to_le_bytes());
}

/// 超上限**不许静默截断**（规范 §29.3）：进表的盏数封顶，剩下的记进 `dropped`。
#[test]
fn light_table_caps_loudly_instead_of_dropping_silently() {
  let slot = GpuLight {
    placeKind: [0.0, 1.0, 0.0, LIGHT_KIND_DISTANT],
    colorInt: [1.0, 1.0, 1.0, 1.0],
    axisNum: [0.0, 0.0, 0.0, 1.0],
    coneFlags: [0.0, 0.0, 0.0, 0.0],
    diffuseSpecular: [1.0, 1.0, 0.0, 0.0],
  };
  let many = vec![slot; LIGHT_CAP + 3];
  let table = LightTable::fromSlots(&many);
  assert_eq!(table.len(), LIGHT_CAP, "进表的最多 LIGHT_CAP 盏");
  assert_eq!(table.dropped(), 3, "装不下的必须报数");
  assert_eq!(table.bytes()[0..4], 8.0f32.to_le_bytes());

  // 逐个 push 与整批给是同一个口径。
  let mut one_by_one = LightTable::new();
  for _ in 0..(LIGHT_CAP + 3) {
    one_by_one.push(slot);
  }
  assert_eq!(one_by_one.len(), table.len());
  assert_eq!(one_by_one.dropped(), table.dropped());
  assert_eq!(one_by_one.bytes(), table.bytes());

  // 空表：盏数 0、字节全零，不是「一盏黑灯」。
  let empty = LightTable::new();
  assert!(empty.is_empty());
  assert_eq!(empty.dropped(), 0);
  assert!(empty.bytes().iter().all(|b| *b == 0));
}

/// 推送常量必须是 256 字节、字段偏移 0/64/80/96/112/128/144/160/176/192/208/224/240——这些数
/// 是着色器的字节口径。
/// deepseek发现问题-20161215：问题 3，新增 `model` / `nmat` 各三行，144 → 240。
/// `2026-12-16`：环境项改成分半球两色，末尾加 `sky` 一个 vec4。
#[test]
fn push_constants_layout_matches_the_shader() {
  use core::mem::{align_of, size_of};
  assert_eq!(size_of::<PushConstants>(), 256);
  assert_eq!(align_of::<PushConstants>(), 4);
  assert_eq!(core::mem::offset_of!(PushConstants, mvp), 0);
  assert_eq!(core::mem::offset_of!(PushConstants, light), 64);
  assert_eq!(core::mem::offset_of!(PushConstants, base), 80);
  assert_eq!(core::mem::offset_of!(PushConstants, params), 96);
  assert_eq!(core::mem::offset_of!(PushConstants, extra), 112);
  // 第 6 个 vec4：浮动位移的 t / 振幅 / 相位 / 角速度。
  assert_eq!(core::mem::offset_of!(PushConstants, anim), 128);
  // 第 7–9 个 vec4：模型矩阵三行（平移在 `.w`）。
  assert_eq!(core::mem::offset_of!(PushConstants, model), 144);
  // 第 10–12 个 vec4：逆转置法线矩阵三行（`.w` 运天顶色）。
  assert_eq!(core::mem::offset_of!(PushConstants, nmat), 192);
  // 第 13 个 vec4：地平色 + 方向色开关。
  assert_eq!(core::mem::offset_of!(PushConstants, sky), 240);
}

/// `as_bytes` 的长度必须与 `size_of` 一致，且逐字节能对上第一个字段。
#[test]
fn push_constants_bytes_are_the_struct_bytes() {
  let push = PushConstants {
    mvp: core::array::from_fn(|i| i as f32),
    light: [0.0, 0.0, 1.0, 0.75],
    base: [1.0, 0.5, 0.25, 1.0],
    params: [0.16, 0.0, 0.0, 0.0],
    extra: [0.0, 0.0, 0.0, 0.0],
    anim: [1.5, 0.4, 2.0, 1.1],
    model: [[1.0, 0.0, 0.0, 2.5], [0.0, 2.0, 0.0, -1.0], [0.0, 0.0, 1.0, 4.0]],
    nmat: [[0.5, 0.0, 0.0, 0.0], [0.0, 0.25, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]],
    sky: [0.0, 0.0, 0.0, 0.0],
  };
  let bytes = push.as_bytes();
  assert_eq!(bytes.len(), 256);
  assert_eq!(&bytes[0..4], &0.0f32.to_le_bytes());
  assert_eq!(&bytes[4..8], &1.0f32.to_le_bytes());
  // 64 字节处是 light，最后一个字是 w。
  assert_eq!(&bytes[76..80], &0.75f32.to_le_bytes());
  // 128 字节处是 anim，前三字是 t / 振幅 / 相位。
  assert_eq!(&bytes[128..132], &1.5f32.to_le_bytes());
  assert_eq!(&bytes[132..136], &0.4f32.to_le_bytes());
  assert_eq!(&bytes[136..140], &2.0f32.to_le_bytes());
  // 144 字节处是 model 第 0 行，最后一个字是平移 x；192 字节处是 nmat 第 0 行。
  assert_eq!(&bytes[156..160], &2.5f32.to_le_bytes());
  assert_eq!(&bytes[192..196], &0.5f32.to_le_bytes());
}

/// 顶点交错：每个顶点 32 字节，位置 @0、法线 @12、UV @24。
#[test]
fn interleaved_vertices_are_thirty_two_bytes_each() {
  let (positions, normals, _) = tiny_mesh();
  let uvs = [[0.1, 0.2], [0.3, 0.4], [0.5, 0.6]];
  let mesh = SceneMesh {
    positions: &positions,
    normals: &normals,
    uvs: &uvs,
    indices: &[0, 1, 2],
  };
  let bytes = mesh.interleaved();
  assert_eq!(VERTEX_STRIDE, 32);
  assert_eq!(bytes.len(), 3 * VERTEX_STRIDE as usize);
  assert_eq!(&bytes[0..4], &0.0f32.to_le_bytes());
  assert_eq!(&bytes[12..16], &0.0f32.to_le_bytes());
  // UV 在第 24 字节：u @24、v @28。
  assert_eq!(&bytes[24..28], &0.1f32.to_le_bytes());
  assert_eq!(&bytes[28..32], &0.2f32.to_le_bytes());
}

/// `uvs` 为空时按 §7 回退 (0,0)：交错缓冲里 UV 八字节全零。
#[test]
fn empty_uvs_fall_back_to_zero_zero() {
  let (positions, normals, _) = tiny_mesh();
  let mesh = SceneMesh {
    positions: &positions,
    normals: &normals,
    uvs: &[],
    indices: &[0, 1, 2],
  };
  let bytes = mesh.interleaved();
  for vertex in 0..positions.len() {
    let at = vertex * VERTEX_STRIDE as usize;
    assert_eq!(&bytes[at + 24..at + 32], &[0u8; 8]);
  }
}

/// `uvs` 非空但长度与位置数不符必须报错；空切片合法。
#[test]
fn uvs_length_mismatch_is_rejected() {
  let (positions, normals, indices) = tiny_mesh();
  let short = [[0.1, 0.2]; 2];
  let mesh = SceneMesh {
    positions: &positions,
    normals: &normals,
    uvs: &short,
    indices: &indices,
  };
  assert!(mesh.validate().is_err(), "UV 数量与位置数量不一致必须拦");
  let empty = SceneMesh {
    positions: &positions,
    normals: &normals,
    uvs: &[],
    indices: &indices,
  };
  assert!(empty.validate().is_ok(), "空 UV 切片合法");
}

/// 校验拦三类错误：数量不等、下标越界、下标不是 3 的倍数。
#[test]
fn validate_catches_broken_meshes() {
  let (positions, normals, indices) = tiny_mesh();
  let good = SceneMesh {
    positions: &positions,
    normals: &normals[..2],
    uvs: &[],
    indices: &indices,
  };
  assert!(good.validate().is_err(), "位置与法线数量不等必须拦");
  let good = SceneMesh {
    positions: &positions,
    normals: &normals,
    uvs: &[],
    indices: &[0, 1, 9],
  };
  assert!(good.validate().is_err(), "下标越界必须拦");
  let good = SceneMesh {
    positions: &positions,
    normals: &normals,
    uvs: &[],
    indices: &[0, 1],
  };
  assert!(good.validate().is_err(), "下标数不是 3 的倍数必须拦");
  let good = SceneMesh {
    positions: &positions,
    normals: &normals,
    uvs: &[],
    indices: &indices,
  };
  assert!(good.validate().is_ok());
}

/// 越界贴图号按 0（白兜底）；表长 0 也返回 0，不 panic。
#[test]
fn out_of_range_texture_falls_back_to_zero() {
  assert_eq!(resolveTexture(5, 3), 0);
  assert_eq!(resolveTexture(2, 3), 2);
  assert_eq!(resolveTexture(0, 0), 0);
}

/// arena 的三段账必须自洽：两段长度都是对齐的整数倍，对齐补白之后的总量装得进容量。
///
/// 这条错了的表现不是「报错」而是**索引读到顶点数据或越界**——`vkCmdBindIndexBuffer`
/// 只查「偏移是不是 4 的倍数」，越界要到校验层才出声。
#[test]
fn arena_plan_fits_after_alignment_padding() {
  for &(vertices, indices) in &[(3usize, 3usize), (561, 3072), (138_912, 824_112), (1, 3)] {
    let (vertex_bytes, index_bytes, capacity) = arenaPlan(vertices, indices);
    assert_eq!(vertex_bytes % 4, 0);
    assert_eq!(index_bytes % 4, 0);
    let padded = vertex_bytes.div_ceil(VERTEX_ALIGN) * VERTEX_ALIGN + index_bytes;
    assert!(
      padded <= capacity,
      "顶点 {vertices} / 索引 {indices}：对齐后要 {padded} 字节，容量只有 {capacity}"
    );
    assert_eq!(capacity % 256, 0, "容量要对齐到 256，否则 arena 会白抬一次");
  }
}

fn zero_push() -> PushConstants {
  PushConstants {
    mvp: [0.0; 16],
    light: [0.0; 4],
    base: [0.0; 4],
    params: [0.0; 4],
    extra: [0.0; 4],
    anim: [0.0; 4],
    model: [[0.0; 4]; 3],
    nmat: [[0.0; 4]; 3],
    sky: [0.0; 4],
  }
}

fn instance(index_count: u32, firstIndex: u32, vertexOffset: i32) -> SceneInstance {
  SceneInstance {
    push: zero_push(),
    firstIndex,
    index_count,
    vertexOffset,
    twoSided: false,
    specular_color: [0.5; 3],
    texture: 0,
    emissive: [0.0; 4],
  }
}

/// 245 块的场景：命令流 245 条 × 20 B，字节能反解回来，字段逐一对上。
#[test]
fn indirect_stream_count_bytes_and_roundtrip_match_blocks() {
  const BLOCKS: usize = 245;
  let instances: Vec<SceneInstance> = (0..BLOCKS).map(|k| instance(3072, k as u32, 0)).collect();
  let cmds = IndirectCommands::from_scene(&instances);
  assert_eq!(cmds.commandCount(), BLOCKS);
  let bytes = cmds.bytes();
  assert_eq!(bytes.len(), BLOCKS * IndirectCommands::STRIDE as usize);
  let parsed = IndirectCommands::parse(&bytes);
  assert_eq!(parsed, cmds.commands);
  for (k, cmd) in parsed.iter().enumerate() {
    assert_eq!(cmd.index_count, 3072);
    assert_eq!(cmd.instance_count, 1);
    assert_eq!(cmd.firstIndex, k as u32);
    assert_eq!(cmd.vertexOffset, 0);
    assert_eq!(cmd.firstInstance, k as u32);
  }
}

/// `index_count == 0` 的空块不产生命令；间接路径非空记 1、全空记 0。
#[test]
fn indirect_empty_blocks_are_skipped_and_draw_count_split() {
  let mixed = vec![instance(0, 0, 0), instance(3072, 1, 0), instance(0, 2, 0)];
  let cmds = IndirectCommands::from_scene(&mixed);
  assert_eq!(cmds.commandCount(), 1);
  assert_eq!(cmds.commands[0].firstInstance, 1);
  assert_eq!(IndirectCommands::drawCount(&mixed), 1);

  let all_empty = vec![instance(0, 0, 0), instance(0, 1, 0)];
  let cmds_empty = IndirectCommands::from_scene(&all_empty);
  assert_eq!(cmds_empty.commandCount(), 0);
  assert_eq!(IndirectCommands::drawCount(&all_empty), 0);
  assert!(IndirectCommands::parse(&[]).is_empty());
}

/// L1 vs L0 的计数分水岭：245 块在直接路径提交 245 次，间接路径整批只记 1 次派发。
#[test]
fn direct_submits_245_but_indirect_submits_one() {
  const BLOCKS: usize = 245;
  let instances: Vec<SceneInstance> = (0..BLOCKS).map(|k| instance(3072, k as u32, 0)).collect();
  // L1：按有效实例数逐条 `draw_indexed`。
  let direct_draws = instances.iter().filter(|i| i.index_count > 0).count() as u32;
  // L0：整批一条 `draw_indexed_indirect`。
  let indirect_draws = IndirectCommands::drawCount(&instances);
  assert_eq!(direct_draws, BLOCKS as u32);
  assert_eq!(indirect_draws, 1);
  assert_ne!(direct_draws, indirect_draws);
}
