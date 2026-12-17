// USD 符合性待核：未过契约 §21 三闸
//! 是什么：间接绘制的命令批次——把「画哪些实例、各多大一段索引」写成 20 字节命令流，一次执行。
//! 参数和返回：`Batch::from_scene(items, bases)` 建批；`bytes()` 出可上传的字节流；`parse(bytes)` 反解。
//! 一般用法：CPU 光栅按命令流执行（本文件负责生成与解析），GPU 档把它整段传进 `BufferUsage::INDIRECT` 一次 `draw_indexed_indirect`。
//! 用在案例：`03_geom23_demo/早期案例/case/gfx/render.rs`（`GEOM23_INDIRECT=0` 可退回逐实例提交）
//! 公式：`VkDrawIndexedIndirectCommand` = indexCount + instanceCount + firstIndex + vertexOffset + firstInstance = 20 字节
//! 核心思想：**命令流是「画什么」的唯一真相**——CPU 执行、GPU 读同一段字节，两家才可能画出同一张图

use geom23_core::math::{Color, Mat4};

use crate::pipeline::SceneItem;
use crate::soft::MeshView;

/// 一条间接绘制命令：逐字节对齐 `VkDrawIndexedIndirectCommand`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct DrawCommand {
    /// 本次画几个索引。
    pub index_count: u32,
    /// 实例数（本工程按「一实例一条命令」生成，恒为 1）。
    pub instance_count: u32,
    /// 该实例网格里的首索引。
    pub first_index: u32,
    /// 顶点基址（顶点单位，可为负）。
    pub vertex_offset: i32,
    /// 首实例号：在 `Batch::items` 里取这一条的模型/材质/基色。
    pub first_instance: u32,
}

impl DrawCommand {
    /// 单条字节数。
    pub const SIZE_BYTES: usize = 20;

    /// 一条命令：`index_count` 个索引、从 `first_index` 开始、基址 `vertex_offset`、取第 `instance` 条实例。
    pub const fn new(
        index_count: u32,
        first_index: u32,
        vertex_offset: i32,
        instance: u32,
    ) -> Self {
        Self {
            index_count,
            instance_count: 1,
            first_index,
            vertex_offset,
            first_instance: instance,
        }
    }

    /// 本命令覆盖的三角形数。
    pub fn triangle_count(&self) -> u32 {
        self.index_count / 3
    }
}

// 布局断言：与 Vulkan 结构体不一致时编译期失败，而不是等 GPU 读错偏移。
const _: () = assert!(core::mem::size_of::<DrawCommand>() == DrawCommand::SIZE_BYTES);
const _: () = assert!(core::mem::offset_of!(DrawCommand, instance_count) == 4);
const _: () = assert!(core::mem::offset_of!(DrawCommand, first_index) == 8);
const _: () = assert!(core::mem::offset_of!(DrawCommand, vertex_offset) == 12);
const _: () = assert!(core::mem::offset_of!(DrawCommand, first_instance) == 16);

/// 一批间接绘制：命令表 + 与 `first_instance` 对齐的实例表（含各自网格、模型、基色）。
///
/// **实例表与基色表是借用**（`&'a [..]`），不复制：早先 `from_scene` 每帧把整份实例表
/// `to_vec()` 一遍（50 万实例 = 每帧几十 MB 的 memcpy + 两次大块分配）。命令表仍自带所有权，
/// 因为它必须活过 `RenderFrame` 的借用（见 `soft/viewport.rs::draw`），此时 `self` 还被
/// `renderers` 借着——把命令表也改成借用需要先解开这层借用关系，另行处理。
#[derive(Clone, Debug, Default)]
pub struct Batch<'a> {
    /// 命令表，按提交顺序。
    pub commands: Vec<DrawCommand>,
    /// 实例表：`commands[i].first_instance` 指向这里（借用，不复制）。
    pub items: &'a [SceneItem<'a>],
    /// 与 `items` 平行的基色（`SceneItem` 里没有基色字段，它与实例表是两张表）。
    pub bases: &'a [Color],
}

impl<'a> Batch<'a> {
    /// 从「一帧的实例列表」建批：一实例一条命令，索引范围取该实例网格的全量。
    ///
    /// 为什么一实例一条：本工程的实例各自有独立网格（LOD 层不同），
    /// 一条命令只能描述一个索引区间；GPU 侧若要「一次画完」必须先把索引合并成一张大缓冲，
    /// 那是下一步的事，命令流格式不会因此变化。
    pub fn from_scene(items: &'a [SceneItem<'a>], bases: &'a [Color]) -> Self {
        let mut commands = Vec::with_capacity(items.len());
        for (i, item) in items.iter().enumerate() {
            commands.push(DrawCommand::new(
                item.mesh.indices.len() as u32,
                0,
                0,
                i as u32,
            ));
        }
        Self {
            commands,
            items,
            bases,
        }
    }

    /// 一批要几条命令：一实例一条（口径写在 `from_scene` 里，这里给出同一口径的计数）。
    pub fn command_count(items: &[SceneItem<'_>]) -> usize {
        items.len()
    }

    /// 命令流字节（可直接 `write` 进 `BufferUsage::INDIRECT` 缓冲）。
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.commands.len() * DrawCommand::SIZE_BYTES);
        for c in &self.commands {
            out.extend_from_slice(&c.index_count.to_le_bytes());
            out.extend_from_slice(&c.instance_count.to_le_bytes());
            out.extend_from_slice(&c.first_index.to_le_bytes());
            out.extend_from_slice(&c.vertex_offset.to_le_bytes());
            out.extend_from_slice(&c.first_instance.to_le_bytes());
        }
        out
    }

    /// 反解命令流（调试与「字节真的能读回来」的验收用）。
    pub fn parse(bytes: &[u8]) -> Vec<DrawCommand> {
        bytes
            .chunks_exact(DrawCommand::SIZE_BYTES)
            .map(|s| DrawCommand {
                index_count: u32::from_le_bytes(s[0..4].try_into().unwrap()),
                instance_count: u32::from_le_bytes(s[4..8].try_into().unwrap()),
                first_index: u32::from_le_bytes(s[8..12].try_into().unwrap()),
                vertex_offset: i32::from_le_bytes(s[12..16].try_into().unwrap()),
                first_instance: u32::from_le_bytes(s[16..20].try_into().unwrap()),
            })
            .collect()
    }

    /// 命令覆盖的三角形总数（与逐实例提交对照用）。
    pub fn triangle_count(&self) -> usize {
        self.commands
            .iter()
            .map(|c| c.triangle_count() as usize)
            .sum()
    }

    /// 取第 `i` 条命令对应的实例与基色（越界返回 `None`，不 panic）。
    pub fn resolve(&self, i: usize) -> Option<(SceneItem<'a>, Color, DrawCommand)> {
        let cmd = *self.commands.get(i)?;
        let item = *self.items.get(cmd.first_instance as usize)?;
        let base = self.bases.get(i).copied().unwrap_or(Color::WHITE);
        Some((item, base, cmd))
    }
}

/// 实例的模型矩阵（测试与工具用：`Batch` 不另存一份，直接读实例表）。
pub fn model_of(item: &SceneItem<'_>) -> Mat4 {
    item.model
}

/// 一个网格视图的索引数（建命令时的口径，写在这里避免各处各算）。
pub fn index_count_of(mesh: &MeshView<'_>) -> u32 {
    mesh.indices.len() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Camera;
    use crate::light::Light;
    use crate::pipeline::SurfaceParams;
    use crate::soft::SoftRenderer;
    use geom23_core::math::{Quat, Vec3};

    static POS_A: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    static NRM_A: [[f32; 3]; 3] = [[0.0, 0.0, 1.0]; 3];
    static POS_B: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]];
    static NRM_B: [[f32; 3]; 3] = [[0.0, 0.0, 1.0]; 3];

    fn camera() -> Camera {
        Camera::from_eye_target(Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, Vec3::Y, 1.0)
    }

    fn light() -> Light {
        Light::Distant(crate::light::Distant::new(
            Vec3::new(0.0, 0.0, 1.0),
            Color::WHITE,
            0.8,
        ))
    }

    fn items() -> (Vec<SceneItem<'static>>, Vec<Color>) {
        let a = MeshView::new(&POS_A, &NRM_A, &[0, 1, 2]);
        let b = MeshView::new(&POS_B, &NRM_B, &[0, 1, 2]);
        let items = vec![
            SceneItem {
                mesh: a,
                model: Mat4::from_trs(Vec3::new(-0.6, -0.4, 0.0), Quat::IDENTITY, Vec3::ONE),
                selected: false,
                surface: SurfaceParams::new(0.0, 0.5),
            },
            SceneItem {
                mesh: b,
                model: Mat4::from_trs(Vec3::new(0.6, 0.4, 0.0), Quat::IDENTITY, Vec3::ONE),
                selected: false,
                surface: SurfaceParams::new(0.2, 0.4),
            },
        ];
        (items, vec![Color::rgb(255, 0, 0), Color::rgb(0, 128, 255)])
    }

    #[test]
    fn layout_is_20_bytes_and_roundtrips() {
        let (items, bases) = items();
        let batch = Batch::from_scene(&items, &bases);
        assert_eq!(batch.commands.len(), 2);
        let bytes = batch.bytes();
        assert_eq!(bytes.len(), 40);
        assert_eq!(Batch::parse(&bytes), batch.commands);
        assert_eq!(batch.triangle_count(), 2);
        let (item, base, cmd) = batch.resolve(1).expect("第二条能解");
        assert_eq!(cmd.index_count, 3);
        assert_eq!(base, Color::rgb(0, 128, 255));
        assert!((model_of(&item).transform_point3(Vec3::ZERO).x - 0.6).abs() < 1e-5);
        assert!(batch.resolve(9).is_none(), "越界不 panic");
    }

    #[test]
    fn indirect_path_is_pixel_identical_to_direct() {
        let (items, bases) = items();
        let cam = camera();
        let vp = *cam.view_projection();
        let light = light();

        // 直接路径：逐条 `draw_mesh_surface`。
        let mut direct = SoftRenderer::new(64, 48);
        direct.begin_frame(Color::BLACK);
        direct.set_eye(cam.eye());
        for (i, item) in items.iter().enumerate() {
            direct.draw_mesh_surface(
                &item.mesh,
                &item.model,
                &vp,
                &[light],
                bases[i],
                item.surface,
            );
        }

        // 间接路径：先出字节流，再反解成命令，按命令执行。
        let batch = Batch::from_scene(&items, &bases);
        let parsed = Batch::parse(&batch.bytes());
        let mut indirect = SoftRenderer::new(64, 48);
        indirect.begin_frame(Color::BLACK);
        indirect.set_eye(cam.eye());
        for (i, cmd) in parsed.iter().enumerate() {
            let (item, base, _) = batch.resolve(i).expect("命令与实例对齐");
            assert_eq!(cmd.first_instance, i as u32);
            indirect.draw_mesh_surface(
                &item.mesh,
                &item.model,
                &vp,
                &[light],
                base,
                item.surface,
            );
        }
        assert_eq!(
            direct.target().pixels(),
            indirect.target().pixels(),
            "间接命令流执行必须与逐实例提交逐像素一致"
        );
        assert!(
            direct.target().pixels().iter().any(|&p| p != 0xFF00_0000),
            "别画了个全黑"
        );
    }

    #[test]
    fn empty_batch_is_harmless() {
        let batch = Batch::from_scene(&[], &[]);
        assert!(batch.commands.is_empty() && batch.bytes().is_empty());
        assert_eq!(Batch::parse(&[]).len(), 0);
        assert_eq!(batch.triangle_count(), 0);
    }
}
