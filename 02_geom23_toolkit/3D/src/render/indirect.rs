// USD 符合性待核：未过契约 §21 三闸
//! 是什么：间接绘制的命令缓冲——CPU 侧把「画哪一块、多大一块」写进字节流，GPU 侧一次提交。
//! 参数和返回：`DrawIndexedIndirectCommand`（20B/条）；`build(commands)` → `Vec<u8>`；`from_meshlet(meshlet)` 生成一条。
//! 一般用法：CPU 剔除后为每个可见 meshlet 生成一条命令，写进 `BufferUsage::INDIRECT` 缓冲，调 `draw_indexed_indirect`。
//! 用在案例：暂无（案例一实例一 draw call；GPU 驱动的 meshlet 管线才需要它）
//! 公式：Vulkan `VkDrawIndexedIndirectCommand` = indexCount(4) + instanceCount(4) + firstIndex(4) + vertexOffset(4) + firstInstance(4) = 20B
//! 核心思想：**indirect 让「画什么」从 CPU 的 draw call 变成 GPU 读的一段内存**——draw call 数量与物体数解耦

use crate::geom::meshlet::Meshlet;

/// 一条间接绘制命令：布局**必须**与 `VkDrawIndexedIndirectCommand` 逐字节一致。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct DrawIndexedIndirectCommand {
    /// 本次画几个索引（= 3 × 三角形数）。
    pub index_count: u32,
    /// 实例数（meshlet 管线通常 1）。
    pub instance_count: u32,
    /// 索引缓冲里的首索引。
    pub first_index: u32,
    /// 顶点偏移（加到每个索引上；`i32`，因为可以为负）。
    pub vertex_offset: i32,
    /// 首实例号（用来在实例数据里取参数）。
    pub first_instance: u32,
}

impl DrawIndexedIndirectCommand {
    /// 单条字节数。
    pub const SIZE_BYTES: usize = 20;

    /// 普通一条：`index_count` 个索引，从 `first_index` 开始。
    pub fn new(index_count: u32, first_index: u32, base_vertex: i32) -> Self {
        Self {
            index_count,
            instance_count: 1,
            first_index,
            vertex_offset: base_vertex,
            first_instance: 0,
        }
    }

    /// 由 meshlet 生成：meshlet 的三角形需要先被展开成一张「全局索引缓冲」，
    /// `first_index` 指向本簇在其中的位置，`vertex_offset = 0`（簇顶点号已经是全局号）。
    pub fn from_meshlet(meshlet: &Meshlet, first_index: u32) -> Self {
        Self::new(meshlet.triangles.len() as u32, first_index, 0)
    }

    /// 本命令覆盖的三角形数。
    pub fn triangle_count(&self) -> u32 {
        self.index_count / 3
    }
}

// 布局断言：与 Vulkan 结构体不一致时编译期失败，而不是等 GPU 读错偏移。
const _: () = assert!(core::mem::size_of::<DrawIndexedIndirectCommand>() == 20);
const _: () = assert!(core::mem::offset_of!(DrawIndexedIndirectCommand, instance_count) == 4);
const _: () = assert!(core::mem::offset_of!(DrawIndexedIndirectCommand, first_index) == 8);
const _: () = assert!(core::mem::offset_of!(DrawIndexedIndirectCommand, vertex_offset) == 12);
const _: () = assert!(core::mem::offset_of!(DrawIndexedIndirectCommand, first_instance) == 16);

/// 把命令表打成字节流（直接 `memcpy` 进 indirect 缓冲）。
pub fn build(commands: &[DrawIndexedIndirectCommand]) -> Vec<u8> {
    let mut out = Vec::with_capacity(commands.len() * DrawIndexedIndirectCommand::SIZE_BYTES);
    for c in commands {
        out.extend_from_slice(&c.index_count.to_le_bytes());
        out.extend_from_slice(&c.instance_count.to_le_bytes());
        out.extend_from_slice(&c.first_index.to_le_bytes());
        out.extend_from_slice(&c.vertex_offset.to_le_bytes());
        out.extend_from_slice(&c.first_instance.to_le_bytes());
    }
    out
}

/// 反解字节流（单测与调试用；不在热路径）。
pub fn parse(bytes: &[u8]) -> Vec<DrawIndexedIndirectCommand> {
    bytes
        .chunks_exact(DrawIndexedIndirectCommand::SIZE_BYTES)
        .map(|s| DrawIndexedIndirectCommand {
            index_count: u32::from_le_bytes(s[0..4].try_into().unwrap()),
            instance_count: u32::from_le_bytes(s[4..8].try_into().unwrap()),
            first_index: u32::from_le_bytes(s[8..12].try_into().unwrap()),
            vertex_offset: i32::from_le_bytes(s[12..16].try_into().unwrap()),
            first_instance: u32::from_le_bytes(s[16..20].try_into().unwrap()),
        })
        .collect()
}

/// 为「可见 meshlet 列表」生成命令表：把每个簇的三角形展开进 `expanded`（全局索引），返回命令。
///
/// 这一步是 GPU-driven 的 CPU 参考实现：`expanded` 与命令缓冲都可直接上传，
/// GPU 端只负责按命令读，不再逐物体发 draw。
pub fn from_visible_meshlets(
    mesh: &crate::geom::mesh::Mesh,
    visible: &[usize],
    meshlets: &[Meshlet],
) -> (Vec<u32>, Vec<DrawIndexedIndirectCommand>) {
    let mut expanded: Vec<u32> = Vec::new();
    let mut commands: Vec<DrawIndexedIndirectCommand> = Vec::with_capacity(visible.len());
    for &i in visible {
        let Some(ml) = meshlets.get(i) else { continue };
        let first_index = expanded.len() as u32;
        for t in ml.triangles.chunks_exact(3) {
            for &l in t {
                expanded.push(ml.vertices[l as usize]);
            }
        }
        commands.push(DrawIndexedIndirectCommand::from_meshlet(ml, first_index));
    }
    let _ = mesh;
    (expanded, commands)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::meshlet::build_default;
    use crate::geom::ops::sphere::uv_sphere_with as uv_sphere;

    #[test]
    fn layout_is_20_bytes() {
        assert_eq!(core::mem::size_of::<DrawIndexedIndirectCommand>(), 20);
    }

    #[test]
    fn build_parse_roundtrip() {
        let cs = vec![
            DrawIndexedIndirectCommand::new(366, 0, 0),
            DrawIndexedIndirectCommand::new(3, 366, -4),
        ];
        let bytes = build(&cs);
        assert_eq!(bytes.len(), 40);
        assert_eq!(parse(&bytes), cs);
    }

    #[test]
    fn meshlet_commands_cover_all_triangles() {
        let m = uv_sphere(16, 12);
        let ms = build_default(&m);
        let visible: Vec<usize> = (0..ms.len()).collect();
        let (expanded, cmds) = from_visible_meshlets(&m, &visible, &ms);
        assert_eq!(cmds.len(), ms.len());
        assert_eq!(expanded.len(), m.indices().len());
        let tris: u32 = cmds.iter().map(|c| c.triangle_count()).sum();
        assert_eq!(tris as usize, m.indices().len() / 3);
        // 命令的 first_index 必须连续衔接，且落在展开缓冲里。
        let mut expect = 0u32;
        for c in &cmds {
            assert_eq!(c.first_index, expect);
            expect += c.index_count;
        }
        assert_eq!(expect as usize, expanded.len());
    }

    #[test]
    fn out_of_range_meshlet_is_skipped() {
        let m = uv_sphere(8, 6);
        let ms = build_default(&m);
        let (_, cmds) = from_visible_meshlets(&m, &[0, 999], &ms);
        assert_eq!(cmds.len(), 1, "越界 id 直接跳过，不 panic");
    }
}
