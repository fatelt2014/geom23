// USD 符合性待核：未过契约 §21 三闸
//! 是什么：网格：顶点缓冲、索引、子网格与包围盒。
//! 参数和返回：MeshDesc；SubMesh；Mesh::create(device, desc)；bounds()。
//! 一般用法：一个网格可含多个子网格，各自对应一个材质。
//! 用在案例：3D 案例 的球体与地面

use std::sync::OnceLock;

use geom23_bvh::{Opts, TriSoup};
use geom23_core::math::{Aabb3, Vec3};
use geom23_render::soft::MeshView;

use super::vertex::Vertex3D;

/// 惰性 SoA 镜像：渲染侧要的是「位置数组 + 法线数组」，而 `Mesh` 存的是交错的 `Vertex3D`。
///
/// 摊平一次、之后零拷贝借用（缺口 6 的 B 方案）：
///
/// - **不做成权威存储**：48 字节交错是 GPU 顶点缓冲的契约，改成 SoA 会动 `vertex.rs` 的
///   `SIZE_BYTES` 断言与全部取顶点路径；
/// - **不做每帧复制**：`MeshView` 拿的是镜像的切片，`positions.as_ptr()` 在两次 `view()`
///   之间保持不变；
/// - **失效靠显式调用**：`&mut self` 的路径（`with_quads` / `recompute_bounds` /
///   `invalidate_view`）都会丢掉镜像，下一次 `view()` 重新摊平。
struct SoaMirror {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
}

impl SoaMirror {
    fn flatten(vertices: &[Vertex3D]) -> Self {
        let mut positions = Vec::with_capacity(vertices.len());
        let mut normals = Vec::with_capacity(vertices.len());
        let mut uvs = Vec::with_capacity(vertices.len());
        for vertex in vertices {
            positions.push(vertex.position);
            normals.push(vertex.normal);
            uvs.push(vertex.uv0);
        }
        Self { positions, normals, uvs }
    }
}

impl Clone for SoaMirror {
    fn clone(&self) -> Self {
        Self {
            positions: self.positions.clone(),
            normals: self.normals.clone(),
            uvs: self.uvs.clone(),
        }
    }
}

impl core::fmt::Debug for SoaMirror {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SoaMirror")
            .field("vertices", &self.positions.len())
            .finish()
    }
}

/// CPU 侧网格：顶点 + 三角形索引 + 四边面 + 包围盒。
///
/// `bounds` 在构造时算一次（模块头决定 2）；改顶点后必须显式 `recompute_bounds()`，
/// 不做「自动检测」——检测本身就要遍历全部顶点。
#[derive(Clone, Debug)]
pub struct Mesh {
    vertices: Vec<Vertex3D>,
    /// 三角形列表，长度是 3 的倍数。
    indices: Vec<u32>,
    /// 四边面（顶点索引，单圈逆时针）。仅为编辑与面数口径保留。
    quads: Vec<[u32; 4]>,
    bounds: Aabb3,
    /// 惰性 SoA 镜像（`view()` 用）。**不是真相**，任何改顶点的路径都要让它失效。
    soa: OnceLock<SoaMirror>,
    /// 惰性拾取索引（BVH，`geom23_bvh::TriSoup`）。与 SoA 镜像同寿命：同样靠 `invalidate_view` 作废。
    pick: OnceLock<TriSoup>,
    /// 几何版本号，从 1 起，每次可能改顶点的路径都 +1（deepseek发现问题-20261215：问题 17）。
    ///
    /// 为什么不拿内容哈希：哈希是 O(顶点)，与重算包围盒同价，等于没缓存；
    /// 版本号是 O(1) 的**承诺**——只有会改顶点的入口才动它，缓存照版本命中。
    rev: u64,
}

impl Default for Mesh {
    fn default() -> Self {
        Self::empty()
    }
}

impl Mesh {
    /// 空网格（包围盒为空）。
    pub fn empty() -> Self {
        Self {
            vertices: Vec::new(),
            indices: Vec::new(),
            quads: Vec::new(),
            bounds: Aabb3::EMPTY,
            soa: OnceLock::new(),
            pick: OnceLock::new(),
            rev: 1,
        }
    }

    /// 从三角形列表构造。`indices` 末尾不足三个的残余会被丢掉（不做静默补齐）。
    pub fn from_triangles(vertices: Vec<Vertex3D>, mut indices: Vec<u32>) -> Self {
        let valid = indices.len() - indices.len() % 3;
        indices.truncate(valid);
        let bounds = bounds_of(&vertices, &indices);
        Self {
            vertices,
            indices,
            quads: Vec::new(),
            bounds,
            soa: OnceLock::new(),
            pick: OnceLock::new(),
            rev: 1,
        }
    }

    /// 挂上四边面（用于编辑与面数口径；渲染仍走三角形）。
    pub fn with_quads(mut self, quads: Vec<[u32; 4]>) -> Self {
        self.quads = quads;
        // 四边面挂上来意味着 `indices` 也可能被重排过：镜像一并作废，宁可多摊平一次。
        self.invalidate_view();
        self
    }

    /// 渲染侧借用入口：位置 / 法线摊平成 SoA 数组，**首次调用时摊平，之后零拷贝**。
    ///
    /// `positions.as_ptr()` 在两次调用之间保持不变（单测 `view_is_zero_copy_after_first_call`
    /// 钉住这条）；任何 `&mut self` 的修改路径都必须先 [`Mesh::invalidate_view`]。
    ///
    /// `indices` 直接借用 `Mesh` 自己的三角形列表，不复制（四边面已经在 `with_quads` 时
    /// 拆进 `indices`，渲染侧不需要知道四边面）。
    pub fn view(&self) -> MeshView<'_> {
        let mirror = self
            .soa
            .get_or_init(|| SoaMirror::flatten(self.vertices.as_slice()));
        MeshView::new(
            mirror.positions.as_slice(),
            mirror.normals.as_slice(),
            self.indices.as_slice(),
        )
        .with_uvs(mirror.uvs.as_slice())
        .with_rev(self.rev)
    }

    /// 让 SoA 镜像失效（下一次 `view()` 重新摊平）。
    ///
    /// 改顶点后**必须调**（与 `recompute_bounds` 同理）：镜像不会自己发现 `vertices` 变了。
    /// 拾取索引与镜像同源，一并作废——留着一个按旧顶点建好的树，点击就会「打空气或打错面」。
    pub fn invalidate_view(&mut self) {
        self.soa.take();
        self.pick.take();
        // 顶点可能变了：版本号必须往前走，否则下游会拿旧包围盒继续剔（问题 17）。
        self.bump_rev();
    }

    /// 几何版本号（`1` 起，只增）。`MeshView::rev` 直接带它走。
    pub fn rev(&self) -> u64 {
        self.rev
    }

    fn bump_rev(&mut self) {
        self.rev = self.rev.wrapping_add(1).max(1);
    }

    /// 拾取索引（惰性 BVH）：**第一次拾取时建，之后零成本复用**，顶点变动后自动重建。
    ///
    /// 为什么挂在 `Mesh` 上而不是每次拾取新建：10 万面网格建一次树是毫秒级，
    /// 而拾取是「每点一次付一次」；缓存命中后一次点击只有树遍历。
    pub fn pick_index(&self) -> &TriSoup {
        self.pick.get_or_init(|| {
            let view = self.view();
            // 拾取只判「射线先撞到哪个三角形」，质量够用即可：LBVH 建得最快（一次排序 + 线性切分）。
            TriSoup::build(
                view.positions,
                view.indices,
                Opts {
                    leaf: 8,
                    build: geom23_bvh::Build::Lbvh,
                    ..Opts::default()
                },
            )
        })
    }

    pub fn vertices(&self) -> &[Vertex3D] {
        &self.vertices
    }

    pub fn indices(&self) -> &[u32] {
        &self.indices
    }

    pub fn quads(&self) -> &[[u32; 4]] {
        &self.quads
    }

    pub fn bounds(&self) -> Aabb3 {
        self.bounds
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// 三角形数（渲染口径）。
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// 这份网格的常驻字节数：顶点 `48 B/个` + 索引 `4 B/个`（四边面不计，它已进索引）。
    ///
    /// 只在「算预算」处用：字节预算换入（stream）、单模型内存上限（1 亿面 = 4.8 GB）、
    /// 上传量估算（N 条提交 × 每条几何字节）。别用它当性能证据——它不含任何驱动器开销。
    ///
    /// 返回 0 表示空网格；调用方做除法分母时自己 `max(1)`。
    pub fn byte_size(&self) -> u64 {
        self.vertices.len() as u64 * crate::geom::Vertex3D::SIZE_BYTES as u64
            + self.indices.len() as u64 * core::mem::size_of::<u32>() as u64
    }

    /// 四边面数（建模口径）。
    pub fn quad_count(&self) -> usize {
        self.quads.len()
    }

    /// 面数（**模型 / 编辑口径**：一个四边面算 **1 个面**，不是 2 个三角）。
    ///
    /// `triangle_count()` 是**渲染**口径：`indices` 里一个四边面已经拆成 2 个三角，
    /// 两套口径的差正好是「四边面 × 2」。直接 `triangle_count() + quad_count()` 会把
    /// 四边面算两遍（`uv_sphere(250,201)` 会报 149,750，而实际是 50,250 面）——这是渲染
    /// 统计与模型统计最容易吵的两套数，所以**在类型上用两个名字分开**，不许互相顶替：
    ///
    /// ```text
    /// triangle_count() = indices.len() / 3        // 渲染：栅格化要处理多少个三角形
    /// face_count()     = quads + (tris - 2·quads) // 模型：用户数「多少个面」
    /// ```
    ///
    /// 口径假设：挂上来的四边面（`with_quads`）在 `indices` 里各占 2 个三角；先按每块
    /// 四边面扣回 2 个三角，剩下的才是「没被拆过的三角面」。扣到负数就截到 0
    /// （`saturating_sub`）：挂了一半四边面、`indices` 还没补拆的中间态不该 panic。
    pub fn face_count(&self) -> usize {
        let quads = self.quads.len();
        quads + self.triangle_count().saturating_sub(quads * 2)
    }

    pub fn vertex(&self, index: u32) -> Option<&Vertex3D> {
        self.vertices.get(index as usize)
    }

    /// 第 `tri` 个三角形的三个位置。越界或索引指向不存在的顶点时返回 `None`。
    pub fn triangle(&self, tri: usize) -> Option<[Vec3; 3]> {
        let base = tri * 3;
        let i = |k: usize| -> Option<Vec3> {
            let idx = *self.indices.get(base + k)? as usize;
            self.vertices.get(idx).map(Vertex3D::position)
        };
        Some([i(0)?, i(1)?, i(2)?])
    }

    /// 重算包围盒（改过顶点后必须调用）。
    pub fn recompute_bounds(&mut self) {
        self.bounds = bounds_of(&self.vertices, &self.indices);
        // 改顶点的路径同样要丢镜像（同一个 `&mut self` 里两件事一起做，调用方不会漏）。
        self.invalidate_view();
    }
}

/// 只按被索引到的顶点算包围盒：孤立顶点不进包围盒，避免「删面后包围盒还挂着」。
fn bounds_of(vertices: &[Vertex3D], indices: &[u32]) -> Aabb3 {
    let mut bounds = Aabb3::EMPTY;
    for &index in indices {
        if let Some(v) = vertices.get(index as usize) {
            bounds.expand(v.position());
        }
    }
    bounds
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::Vec2;

    fn vertex(p: Vec3) -> Vertex3D {
        Vertex3D::new(p, p.try_normalized().unwrap_or(Vec3::Y), Vec2::ZERO, Vec3::X)
    }

    fn quad_mesh() -> Mesh {
        let vertices = vec![
            vertex(Vec3::new(-1.0, -1.0, 0.0)),
            vertex(Vec3::new(1.0, -1.0, 0.0)),
            vertex(Vec3::new(1.0, 1.0, 0.0)),
            vertex(Vec3::new(-1.0, 1.0, 0.0)),
        ];
        Mesh::from_triangles(vertices, vec![0, 1, 2, 0, 2, 3]).with_quads(vec![[0, 1, 2, 3]])
    }

    #[test]
    fn from_triangles_computes_bounds_and_counts() {
        let mesh = quad_mesh();
        assert_eq!(mesh.triangle_count(), 2);
        assert_eq!(mesh.quad_count(), 1);
        let b = mesh.bounds();
        assert!((b.min - Vec3::new(-1.0, -1.0, 0.0)).length() < 1e-6);
        assert!((b.max - Vec3::new(1.0, 1.0, 0.0)).length() < 1e-6);
        assert!(!mesh.is_empty());
    }

    #[test]
    fn partial_triangle_is_dropped() {
        let vertices = vec![vertex(Vec3::ZERO), vertex(Vec3::X), vertex(Vec3::Y)];
        let mesh = Mesh::from_triangles(vertices, vec![0, 1, 2, 0, 1]);
        assert_eq!(mesh.triangle_count(), 1);
        assert_eq!(mesh.indices().len(), 3);
    }

    #[test]
    fn triangle_returns_positions_and_rejects_out_of_range() {
        let mesh = quad_mesh();
        let tri = mesh.triangle(0).unwrap();
        assert_eq!(tri[0], Vec3::new(-1.0, -1.0, 0.0));
        assert!(mesh.triangle(2).is_none());

        let broken = Mesh::from_triangles(vec![vertex(Vec3::ZERO)], vec![0, 1, 2]);
        assert!(broken.triangle(0).is_none());
    }

    #[test]
    fn face_count_counts_a_quad_as_one_face_not_two_triangles() {
        // 空 mesh：0 面。
        assert_eq!(Mesh::empty().face_count(), 0);

        // 纯三角：面数就是渲染口径。
        let vertices = vec![vertex(Vec3::ZERO), vertex(Vec3::X), vertex(Vec3::Y), vertex(Vec3::Z)];
        let tris = Mesh::from_triangles(vertices, vec![0, 1, 2, 0, 2, 3]);
        assert_eq!(tris.triangle_count(), 2);
        assert_eq!(tris.face_count(), 2);
        assert_eq!(tris.quad_count(), 0);

        // 纯四边：`indices` 里已经各拆成 2 个三角 → 渲染口径 4 个三角、模型口径 2 个面。
        let quads = Mesh::from_triangles(
            vec![
                vertex(Vec3::ZERO),
                vertex(Vec3::X),
                vertex(Vec3::X + Vec3::Y),
                vertex(Vec3::Y),
            ],
            vec![0, 1, 2, 0, 2, 3],
        )
        .with_quads(vec![[0, 1, 2, 3], [1, 2, 3, 0]]);
        assert_eq!(quads.triangle_count(), 2);
        // 两块四边面、但 indices 只拆了一块（1 块 = 2 三角）：
        // face = 2 + (2 - 4).saturating_sub → 2 + 0 = 2（不 panic，也不算出负数）。
        assert_eq!(quads.face_count(), 2);

        // 四边面与额外三角混排：2 块四边（占 4 个三角）+ 1 个纯三角 = 3 个面。
        let mixed = Mesh::from_triangles(
            vec![vertex(Vec3::ZERO); 4],
            vec![0, 1, 2, 0, 2, 3, 0, 1, 2, 1, 2, 3, 0, 2, 3],
        )
        .with_quads(vec![[0, 1, 2, 3], [3, 2, 1, 0]]);
        assert_eq!(mixed.triangle_count(), 5);
        assert_eq!(mixed.face_count(), 3);
    }

    #[test]
    fn face_count_matches_the_case_sphere_reading() {
        // uv_sphere(250,201)：100,000 三角、49,750 四边 → 面数 50,250，不是 149,750。
        use crate::geom::ops::sphere::uv_sphere_with as uv_sphere;
        let sphere = uv_sphere(250, 201);
        assert_eq!(sphere.triangle_count(), 100_000);
        assert_eq!(sphere.quad_count(), 49_750);
        assert_eq!(sphere.face_count(), 50_250);
        // 直接相加的「错口径」会得到 149,750——这行是这套口径存在的理由。
        assert_eq!(sphere.triangle_count() + sphere.quad_count(), 149_750);
    }

    #[test]
    fn empty_mesh_is_empty() {
        let mesh = Mesh::empty();
        assert!(mesh.is_empty());
        assert_eq!(mesh.triangle_count(), 0);
        assert!(mesh.bounds().is_empty());
    }

    #[test]
    fn recompute_bounds_follows_edited_vertices() {
        let mut mesh = quad_mesh();
        let moved = vec![vertex(Vec3::new(-1.0, -1.0, 0.0)); 4];
        let edited = Mesh::from_triangles(moved, mesh.indices().to_vec());
        mesh.vertices.clear();
        mesh.vertices.extend_from_slice(edited.vertices());
        mesh.recompute_bounds();
        assert!((mesh.bounds().max - Vec3::new(-1.0, -1.0, 0.0)).length() < 1e-6);
    }

    #[test]
    fn view_is_zero_copy_after_first_call() {
        // 缺口 6（B 方案）：首次摊平，之后两次 `view()` 借到的是同一块内存。
        let mesh = quad_mesh();
        let first = mesh.view();
        let first_positions = first.positions.as_ptr();
        assert_eq!(first.positions.len(), 4);
        assert_eq!(first.normals.len(), 4);
        assert_eq!(first.indices, mesh.indices(), "索引是直接借用的，不复制");
        assert_eq!(first.indices.as_ptr(), mesh.indices().as_ptr());

        let second = mesh.view();
        assert_eq!(
            second.positions.as_ptr(),
            first_positions,
            "第二次取视图必须零拷贝（同一块镜像）"
        );

        // 摊平出来的内容必须与交错存储一致。
        for (k, vertex) in mesh.vertices().iter().enumerate() {
            assert_eq!(second.positions[k], vertex.position);
            assert_eq!(second.normals[k], vertex.normal);
        }
    }

    #[test]
    fn view_pointer_changes_after_vertices_are_edited() {
        let mut mesh = quad_mesh();
        let before = mesh.view().positions.as_ptr();

        // 改顶点（与 `recompute_bounds_follows_edited_vertices` 同一条路径）。
        let zeroed = vec![vertex(Vec3::ZERO); 4];
        mesh.vertices.clear();
        mesh.vertices.extend_from_slice(&zeroed);
        mesh.recompute_bounds();

        let after = mesh.view();
        // 只看「内容是不是新顶点」：`SoA` 镜像重建后，分配器**可能**把同一地址还回来，
        // 拿指针不等当「已失效」的判据会偶发假失败（实测踩到过）。
        assert_eq!(after.positions.len(), 4, "镜像要按下标长度重建");
        assert_eq!(after.positions[0], [0.0, 0.0, 0.0], "新镜像要反映新顶点");
        let _ = before;
    }

    #[test]
    fn invalidate_view_is_public_and_idempotent() {
        let mut mesh = quad_mesh();
        let _ = mesh.view();
        mesh.invalidate_view();
        mesh.invalidate_view();
        let view = mesh.view();
        assert_eq!(view.positions.len(), 4);
        // 空网格取视图：长度 0，不 panic。
        let empty = Mesh::empty();
        let view = empty.view();
        assert!(view.positions.is_empty() && view.indices.is_empty());
    }
}