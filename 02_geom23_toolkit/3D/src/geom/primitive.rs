// USD 符合性待核：未过契约 §21 三闸
//! 是什么：参数化图元生成——**只描述形状**（多大、什么形状），不描述「织多密」。
//! 参数和返回：`uv_sphere(radius)`（基础球）、`cube(half)`（立方体）、`cylinder(radius, half_height)`
//!   （圆柱）、`cone(radius, half_height)`（圆锥）、`pyramid(half, height)`（四棱锥）、
//!   `plane(half, z)`（一块四边形）——都是「最少的闭合织法」。
//! 一般用法：要更密/更圆的形状，拿图元再套 `geom::ops` 的操作（`subdivide` / `project_to_sphere`）。
//! 用在案例：`geom23-demo-min` 的地面、3D 案例 的球与地面
//! 公式：球面 x = r·sinφ·cosθ，y = r·cosφ，z = r·sinφ·sinθ，φ ∈ [0,π]，θ ∈ [0,2π)；法线 = normalize(p − center)
//! 符号：r 半径；φ 极角（按 ring 划分）；θ 方位角（按 segment 划分）；p 顶点位置；center 球心
//! 核心思想：**图元给形状，操作给密度**。球只给「最少的闭合织法」，平面只给一块四边形；
//!   万面球、细分地面都在 `geom::ops` 里做——它们不改变「这是什么形状」，只改变「画多细」。
//!
//! ## 为什么这条线必须划清
//!
//! 把密度写进图元参数（本仓曾经的 `plane(half, cells, z)`、`uv_sphere(segments, rings)`）会有三个后果：
//! ① 每个调用方拿形状之前都要先答一个它不关心的问题，于是抄魔数（一个立方体 + 一块平面的场景
//! 铺了 4608 个三角形）；② 图元参数表无限膨胀（圆柱要 `segments`、立方体要 `bevel`……）；
//! ③ 加密这件事没法复用到别的网格上。

use core::f32::consts::{PI, TAU};

use geom23_core::math::{Vec2, Vec3};

use super::mesh::Mesh;
use super::vertex::Vertex3D;

/// 基础球的经线数（绕 `+Z` 一圈的格子数）：闭合、不退化，够看出「这是颗球」。
pub const BASE_SEGMENTS: u32 = 8;
/// 基础球的纬线环数（含两极各一行）。
pub const BASE_RINGS: u32 = 6;

/// 生成一颗球：半径 `radius`、球心在局部原点、`+Z` 为极轴，**织法是基础织法**（8 × 6）。
///
/// 要更密就用操作：`uv_sphere(1.0).subdivide(6).project_to_sphere(Vec3::ZERO, 1.0)`，
/// 或者直接用显式织密入口 `ops::sphere::uv_sphere_with(segments, rings)`（按解析式织，更准）。
///
/// 约定（`11` §一 / §七-1）：极轴 `+Z`；顶点法线 = 径向；切线沿经线；UV 在 `0..1` 上铺满，
/// 接缝（θ = 0 与 2π）各织一份顶点，位置重合。
pub fn uv_sphere(radius: f32) -> Mesh {
    sphere_mesh(Vec3::ZERO, radius, BASE_SEGMENTS, BASE_RINGS)
}

/// 生成一块朝上的水平面：高度 `z`、边长 `2 × half`（米），**4 个顶点 / 2 个三角形 / 1 个四边面**。
///
/// ## 细分不在这里
///
/// 图元只负责形状。要切成 `cells × cells` 格是**操作**，在网格上做（`geom::ops::subdivide`）。
/// 把它写成参数，等于每个调用方都得先决定「切多细」才能拿到「一块平面」，而多数调用方根本不关心。
///
/// 细分的使用场景只有一个：`render::soft` **不做近平面裁剪**，任一顶点跑到相机背后
/// 整个三角形就被丢掉——一整块大四边形贴在相机脚下时会把地面整块弄没。要扛住这种情况，
/// 调用方自己 `subdivide` 到够细即可，切多细由「相机能贴多近」决定，本函数不预设。
///
/// ## 约定
///
/// - 法线一律 `+Z`；切线一律 `+X`；`uv` 按 `0..1` 铺满整块面。
/// - 绕序从上方（`+Z`）看逆时针（`11` §三），所以带背面剔除的管线也画得出来。
/// - `half <= 0` 或 `z` 非有限时返回空网格（不做静默夹取）。
pub fn plane(half: f32, z: f32) -> Mesh {
    if !half.is_finite() || half <= 0.0 || !z.is_finite() {
        return Mesh::empty();
    }
    // 方向与符号约定（`11` §一）：地面是 `Z = z` 的 **XY 平面**，法线 `+Z`，切线 `+X`。
    let corners = [
        (Vec2::new(0.0, 0.0), Vec3::new(-half, -half, z)),
        (Vec2::new(1.0, 0.0), Vec3::new(half, -half, z)),
        (Vec2::new(1.0, 1.0), Vec3::new(half, half, z)),
        (Vec2::new(0.0, 1.0), Vec3::new(-half, half, z)),
    ];
    let vertices = corners
        .iter()
        .map(|(uv, p)| Vertex3D::new(*p, Vec3::Z, *uv, Vec3::X))
        .collect();
    // 从上方看逆时针：0（左下）→ 1（右下）→ 2（右上），再 0 → 2 → 3（左上）。
    let indices = vec![0, 1, 2, 0, 2, 3];
    Mesh::from_triangles(vertices, indices).with_quads(vec![[0, 1, 2, 3]])
}

/// 生成一个轴对齐立方体：边长 `2 × half`、中心在局部原点、六个面各朝一个世界轴。
///
/// ## 为什么是 24 个顶点而不是 8 个
///
/// 立方体是**硬边**形状：相邻两个面在棱上的法线差 90°。共享 8 个顶点就必须共享法线，
/// 那 8 个顶点只能给「球化」的法线，棱会被涂成一圈渐变。所以每个面各织一份顶点
/// （6 面 × 4 角 = 24 个），顶点数换硬边。三角 12 个、四边面 6 个。
///
/// ## 约定
///
/// - 每个面法线 = 该面外法线（`±X`/`±Y`/`±Z`），切线取 `+X`（法线为 `±X` 时取 `+Y`）。
/// - 每面 UV 单独铺满 `0..1`（立方体贴图不必跨面连续）。
/// - 绕序从**外面**看逆时针（`11` §三）；`half <= 0` 或非有限时返回空网格。
pub fn cube(half: f32) -> Mesh {
    if !half.is_finite() || half <= 0.0 {
        return Mesh::empty();
    }
    let h = half;
    // 每面四个角，按「从外面看逆时针」排；`(corners, normal)`。
    let faces: [([Vec3; 4], Vec3); 6] = [
        (
            [
                Vec3::new(h, -h, -h),
                Vec3::new(h, h, -h),
                Vec3::new(h, h, h),
                Vec3::new(h, -h, h),
            ],
            Vec3::X,
        ),
        (
            [
                Vec3::new(-h, h, -h),
                Vec3::new(-h, -h, -h),
                Vec3::new(-h, -h, h),
                Vec3::new(-h, h, h),
            ],
            Vec3::new(-1.0, 0.0, 0.0),
        ),
        (
            [
                Vec3::new(h, h, -h),
                Vec3::new(-h, h, -h),
                Vec3::new(-h, h, h),
                Vec3::new(h, h, h),
            ],
            Vec3::Y,
        ),
        (
            [
                Vec3::new(-h, -h, -h),
                Vec3::new(h, -h, -h),
                Vec3::new(h, -h, h),
                Vec3::new(-h, -h, h),
            ],
            Vec3::new(0.0, -1.0, 0.0),
        ),
        (
            [
                Vec3::new(-h, -h, h),
                Vec3::new(h, -h, h),
                Vec3::new(h, h, h),
                Vec3::new(-h, h, h),
            ],
            Vec3::Z,
        ),
        (
            [
                Vec3::new(-h, h, -h),
                Vec3::new(h, h, -h),
                Vec3::new(h, -h, -h),
                Vec3::new(-h, -h, -h),
            ],
            Vec3::new(0.0, 0.0, -1.0),
        ),
    ];

    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    let mut quads = Vec::with_capacity(6);
    for (corners, normal) in faces {
        let tangent = if normal.x.abs() > 0.9 { Vec3::Y } else { Vec3::X };
        let base = vertices.len() as u32;
        for (k, p) in corners.iter().enumerate() {
            // 每面 uv：(0,0) (1,0) (1,1) (0,1)——与角点顺序一一对应。
            let uv = Vec2::new((k == 1 || k == 2) as u8 as f32, (k >= 2) as u8 as f32);
            vertices.push(Vertex3D::new(*p, normal, uv, tangent));
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        quads.push([base, base + 1, base + 2, base + 3]);
    }
    Mesh::from_triangles(vertices, indices).with_quads(quads)
}

/// 生成一个正四棱锥：底面是 `z = 0` 上边长 `2 × half` 的正方形，顶点在 `(0, 0, height)`。
///
/// ## 约定
///
/// - 底面法线 `-Z`（朝下），四个侧面法线朝外上方；切线取 `+X`（法线接近 `±X` 时取 `+Y`）。
/// - 三角 6 个（底 2 + 侧 4）、四边面 1 个（底面）；16 个顶点（硬边：底面 4 + 侧面 4 × 3）。
/// - 绕序从外面看逆时针；`half`/`height` 非正或非有限时返回空网格。
pub fn pyramid(half: f32, height: f32) -> Mesh {
    if !half.is_finite() || half <= 0.0 || !height.is_finite() || height <= 0.0 {
        return Mesh::empty();
    }
    let h = half;
    let apex = Vec3::new(0.0, 0.0, height);
    // 底面四角（从上方看逆时针；底面朝下，所以索引顺序要反过来）。
    let base = [
        Vec3::new(-h, -h, 0.0),
        Vec3::new(h, -h, 0.0),
        Vec3::new(h, h, 0.0),
        Vec3::new(-h, h, 0.0),
    ];

    let mut vertices = Vec::with_capacity(16);
    let mut indices = Vec::with_capacity(18);

    // 底面：法线 `-Z`，从下方看逆时针。
    let base_start = 0u32;
    for (k, p) in base.iter().enumerate() {
        let uv = Vec2::new((k == 1 || k == 2) as u8 as f32, (k >= 2) as u8 as f32);
        vertices.push(Vertex3D::new(*p, Vec3::new(0.0, 0.0, -1.0), uv, Vec3::X));
    }
    let quads = vec![[base_start, base_start + 1, base_start + 2, base_start + 3]];
    indices.extend_from_slice(&[base_start, base_start + 2, base_start + 1]);
    indices.extend_from_slice(&[base_start, base_start + 3, base_start + 2]);

    // 四个侧面：底边 (v_i, v_{i+1}) + 顶点。法线逐面算（硬边）。
    for i in 0..4 {
        let v0 = base[i];
        let v1 = base[(i + 1) % 4];
        let normal = (v1 - v0).cross(apex - v0).normalized_or_zero();
        let tangent = if normal.x.abs() > 0.9 { Vec3::Y } else { Vec3::X };
        let start = vertices.len() as u32;
        for (p, uv) in [
            (v0, Vec2::new(0.0, 0.0)),
            (v1, Vec2::new(1.0, 0.0)),
            (apex, Vec2::new(0.5, 1.0)),
        ] {
            vertices.push(Vertex3D::new(p, normal, uv, tangent));
        }
        indices.extend_from_slice(&[start, start + 1, start + 2]);
    }

    Mesh::from_triangles(vertices, indices).with_quads(quads)
}

/// 基础圆柱的侧面数：16 条边，够看出「这是根圆柱」而不至于当球看。
pub const BASE_SIDES: u32 = 16;

/// 生成一根圆柱：轴沿 `+Z`、半径 `radius`、高 `2 × half_height`、中心在局部原点，
/// 侧面**织法是基础织法**（[`BASE_SIDES`] = 16 面）。
///
/// 要更圆就用显式织密入口 `ops::prism::cylinder_with(radius, half_height, sides)`。
///
/// ## 约定
///
/// - 侧面法线沿径向（相邻面共享顶点 → 平滑）；两端的盖是硬边，各织一份顶点、法线 `±Z`。
/// - 三角 64 个（侧 2 × 16 + 盖 2 × 16）、四边面 16 个（侧面）；顶点 2 × 17（侧面，含接缝）+ 2 × 17（盖）。
/// - 绕序从外面看逆时针；`radius`/`half_height` 非正或非有限时返回空网格。
pub fn cylinder(radius: f32, half_height: f32) -> Mesh {
    cylinder_mesh(radius, half_height, BASE_SIDES)
}

/// 圆柱的织法（本文件的唯一实现；`ops::prism` 的显式织密也走这里）。
pub(crate) fn cylinder_mesh(radius: f32, half_height: f32, sides: u32) -> Mesh {
    if !radius.is_finite() || radius <= 0.0 || !half_height.is_finite() || half_height <= 0.0 || sides < 3 {
        return Mesh::empty();
    }
    let n = sides;
    let h = half_height;
    let mut vertices = Vec::with_capacity(((n + 1) * 2 + (n + 1) * 2) as usize);
    let mut indices = Vec::new();
    let mut quads = Vec::with_capacity(n as usize);

    // 侧面：两圈各 n + 1 个顶点（末列是接缝，位置与首列重合、uv 取 1）。
    for k in 0..2 {
        let z = if k == 0 { -h } else { h };
        for i in 0..=n {
            let u = i as f32 / n as f32;
            let theta = TAU * u;
            let (sin_t, cos_t) = theta.sin_cos();
            let radial = Vec3::new(cos_t, sin_t, 0.0);
            vertices.push(Vertex3D::new(
                Vec3::new(radius * cos_t, radius * sin_t, z),
                radial,
                Vec2::new(u, k as f32),
                // 切线沿方位角方向（θ 增大）：∂p/∂θ = (−sinθ, cosθ, 0)。
                Vec3::new(-sin_t, cos_t, 0.0),
            ));
        }
    }
    let stride = n + 1;
    let top = stride;
    for i in 0..n {
        let b0 = i;
        let b1 = i + 1;
        let t1 = top + i + 1;
        let t0 = top + i;
        indices.extend_from_slice(&[b0, b1, t1, b0, t1, t0]);
        quads.push([b0, b1, t1, t0]);
    }

    // 两端盖：中心点 + 一圈 rim，各自独立顶点（硬边，法线 `±Z`）。
    for (sign, z) in [(-1.0f32, -h), (1.0, h)] {
        let normal = Vec3::new(0.0, 0.0, sign);
        let center = vertices.len() as u32;
        vertices.push(Vertex3D::new(
            Vec3::new(0.0, 0.0, z),
            normal,
            Vec2::new(0.5, 0.5),
            Vec3::X,
        ));
        let rim = vertices.len() as u32;
        for i in 0..=n {
            let u = i as f32 / n as f32;
            let theta = TAU * u;
            let (sin_t, cos_t) = theta.sin_cos();
            vertices.push(Vertex3D::new(
                Vec3::new(radius * cos_t, radius * sin_t, z),
                normal,
                Vec2::new(0.5 + 0.5 * cos_t, 0.5 + 0.5 * sin_t),
                Vec3::X,
            ));
        }
        for i in 0..n {
            let a = rim + i;
            let b = rim + i + 1;
            // 从外面看逆时针：底面（−Z）要反过来走。
            if sign < 0.0 {
                indices.extend_from_slice(&[center, b, a]);
            } else {
                indices.extend_from_slice(&[center, a, b]);
            }
        }
    }

    Mesh::from_triangles(vertices, indices).with_quads(quads)
}

/// 生成一个圆锥：底面半径 `radius`、高 `2 × half_height`、轴 `+Z`、底面在 `z = −half_height`、
/// 锥尖在 `z = +half_height`，**包围盒中心在局部原点**（与圆柱 / 立方体同一口径）。
///
/// 约定（`11` §一 / §七-1）：
/// - 侧面法线**平滑**：`normalize(cosθ, sinθ, radius / (2·half_height))`——锥面斜率 `r/h` 的直接结果。
///   锥尖按列各织一份顶点（位置重合、法线各带本列），所以锥尖不会出现一圈硬边。
/// - 底面是硬边：中心 + 一圈 rim 独立顶点、法线 `−Z`。
/// - UV：侧面 `u = i / sides`（接缝各织一份、位置重合）、`v` 底 `0` → 尖 `1`；底面按圆盘铺 `0..1`。
/// - 绕序从外面看逆时针；`radius` / `half_height` 非正或非有限、`sides < 3` 时返回空网格。
pub fn cone(radius: f32, half_height: f32) -> Mesh {
    cone_mesh(radius, half_height, BASE_SIDES)
}

/// 圆锥的织法（本文件的唯一实现；`ops::prism` 的显式织密走这里）。
pub(crate) fn cone_mesh(radius: f32, half_height: f32, sides: u32) -> Mesh {
    if !radius.is_finite()
        || radius <= 0.0
        || !half_height.is_finite()
        || half_height <= 0.0
        || sides < 3
    {
        return Mesh::empty();
    }
    let n = sides;
    let h = half_height;
    // 锥面外法线：沿母线升一个单位高度，半径缩小 `radius / (2h)`。
    let slope = radius / (2.0 * h);
    let normal_at = |theta: f32| -> Vec3 {
        let (sin_t, cos_t) = theta.sin_cos();
        Vec3::new(cos_t, sin_t, slope).normalized_or_zero()
    };
    let mut vertices = Vec::with_capacity((3 * n + 4) as usize);
    let mut indices = Vec::new();

    // 侧面：底圈 `n + 1` 个（末列是接缝），锥尖按列各一份。
    for i in 0..=n {
        let u = i as f32 / n as f32;
        let theta = TAU * u;
        let (sin_t, cos_t) = theta.sin_cos();
        vertices.push(Vertex3D::new(
            Vec3::new(radius * cos_t, radius * sin_t, -h),
            normal_at(theta),
            Vec2::new(u, 0.0),
            // 切线沿方位角方向（θ 增大）：∂p/∂θ = (−sinθ, cosθ, 0)。
            Vec3::new(-sin_t, cos_t, 0.0),
        ));
    }
    let apex = vertices.len() as u32;
    for i in 0..=n {
        let u = i as f32 / n as f32;
        let theta = TAU * u;
        vertices.push(Vertex3D::new(
            Vec3::new(0.0, 0.0, h),
            normal_at(theta),
            Vec2::new(u, 1.0),
            Vec3::new(0.0, 0.0, 1.0),
        ));
    }
    for i in 0..n {
        // 与圆柱侧面第一个三角形同一走向：底 i → 底 i+1 → 顶 i+1（顶边退化成锥尖）。
        indices.extend_from_slice(&[i, i + 1, apex + i + 1]);
    }

    // 底面：中心 + 一圈 rim（硬边，法线 `−Z`）；从外面（−Z 侧）看逆时针。
    let normal = Vec3::new(0.0, 0.0, -1.0);
    let center = vertices.len() as u32;
    vertices.push(Vertex3D::new(
        Vec3::new(0.0, 0.0, -h),
        normal,
        Vec2::new(0.5, 0.5),
        Vec3::X,
    ));
    let rim = vertices.len() as u32;
    for i in 0..=n {
        let u = i as f32 / n as f32;
        let theta = TAU * u;
        let (sin_t, cos_t) = theta.sin_cos();
        vertices.push(Vertex3D::new(
            Vec3::new(radius * cos_t, radius * sin_t, -h),
            normal,
            Vec2::new(0.5 + 0.5 * cos_t, 0.5 + 0.5 * sin_t),
            Vec3::X,
        ));
    }
    for i in 0..n {
        // 底面朝 −Z：与圆柱同一个「反过来走」的判据。
        indices.extend_from_slice(&[center, rim + i + 1, rim + i]);
    }

    Mesh::from_triangles(vertices, indices)
}

// ── 球的织法（本文件的唯一实现；`ops::sphere` 的显式织密也走这三段）─────────────

/// 织顶点：`(segments + 1) × (rings + 1)` 个，接缝与两极都织（不共享索引，硬边不掉）。
pub(crate) fn sphere_lattice(center: Vec3, radius: f32, segments: u32, rings: u32) -> Vec<Vertex3D> {
    let mut vertices = Vec::with_capacity(((segments + 1) * (rings + 1)) as usize);
    for j in 0..=rings {
        let v = j as f32 / rings as f32;
        let phi = -PI * 0.5 + PI * v;
        let (sin_phi, cos_phi) = phi.sin_cos();
        for i in 0..=segments {
            let u = i as f32 / segments as f32;
            let theta = TAU * u;
            let (sin_theta, cos_theta) = theta.sin_cos();

            // 方向与符号约定（`11` §一 / §七-1）：极轴是 `+Z`。生成式先在 Y-up 下写，
            // 再整体过 `R_x(+90°)`：`(x,y,z) → (x,−z,y)`——旋转不翻手性，索引与绕序原样保留。
            let y_up_normal = Vec3::new(cos_phi * sin_theta, sin_phi, cos_phi * cos_theta);
            let normal = Vec3::new(y_up_normal.x, -y_up_normal.z, y_up_normal.y);
            let position = center + normal * radius;
            // 经线方向导数：与法线恒垂直，极点取极限方向而不是零向量（同样过 `R_x(+90°)`）。
            let y_up_tangent = Vec3::new(cos_theta, 0.0, -sin_theta);
            let tangent = Vec3::new(y_up_tangent.x, -y_up_tangent.z, y_up_tangent.y);

            vertices.push(Vertex3D::new(position, normal, Vec2::new(u, v), tangent));
        }
    }
    vertices
}

/// 织索引：格子拆两三角形，两极退化成单三角形（从球外看逆时针）。
pub(crate) fn sphere_indices(segments: u32, rings: u32) -> Vec<u32> {
    let stride = segments + 1;
    let mut indices = Vec::with_capacity((segments * rings * 6) as usize);
    for j in 0..rings {
        for i in 0..segments {
            let a = j * stride + i;
            let b = a + 1;
            let d = (j + 1) * stride + i;
            let c = d + 1;
            // 从球外看逆时针：a（左下）→ b（右下）→ c（右上）→ d（左上）。
            //
            // 两极那两圈各退化成一个点：南极点行 `a == b`，所以只留第二个三角形
            // `(a, c, d)`（那里 a 是极点、c/d 是第一条真环）；北极点行 `c == d`，只留第一个
            // `(a, b, c)`。**不要**在这两行也发两个三角形——`(a, b, c)` 在南极会是零面积，
            // 白占渲染三角形预算（本仓「一个立方体 4500 三角」的同一类账）。
            if j == 0 {
                indices.extend_from_slice(&[a, c, d]);
            } else if j == rings - 1 {
                indices.extend_from_slice(&[a, b, c]);
            } else {
                indices.extend_from_slice(&[a, b, c, a, c, d]);
            }
        }
    }
    indices
}

/// 织四边面：赤道带（去掉两极那两圈）每格一个。
pub(crate) fn sphere_quads(segments: u32, rings: u32) -> Vec<[u32; 4]> {
    let stride = segments + 1;
    let mut quads = Vec::new();
    if rings < 3 {
        return quads;
    }
    for j in 0..rings {
        if j == 0 || j == rings - 1 {
            continue;
        }
        for i in 0..segments {
            let a = j * stride + i;
            let b = a + 1;
            let d = (j + 1) * stride + i;
            let c = d + 1;
            quads.push([a, b, c, d]);
        }
    }
    quads
}

fn sphere_mesh(center: Vec3, radius: f32, segments: u32, rings: u32) -> Mesh {
    if !radius.is_finite() || radius <= 0.0 || !center.is_finite() || segments < 3 || rings < 3 {
        return Mesh::empty();
    }
    Mesh::from_triangles(
        sphere_lattice(center, radius, segments, rings),
        sphere_indices(segments, rings),
    )
    .with_quads(sphere_quads(segments, rings))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_sphere_is_unit_and_closed() {
        let mesh = uv_sphere(1.0);
        for v in mesh.vertices() {
            assert!((v.position().length() - 1.0).abs() < 1e-6);
            assert!((v.normal().length() - 1.0).abs() < 1e-5);
            assert!(v.normal().dot(v.position()) > 0.0, "法线必须朝外");
            assert!(v.tangent().dot(v.normal()).abs() < 1e-5);
        }
        // `11` §一：极轴是 `+Z`，两极贴到 `z = ±1`。
        let b = mesh.bounds();
        assert!(b.min.z > -1.0001 && b.min.z < -0.99);
        assert!(b.max.z < 1.0001 && b.max.z > 0.99);
        // 织法是基础织法：8 经 × 6 环，三角 = 2·s·(r−1) = 80。
        assert_eq!(mesh.vertices().len(), ((BASE_SEGMENTS + 1) * (BASE_RINGS + 1)) as usize);
        assert_eq!(mesh.triangle_count(), (2 * BASE_SEGMENTS * (BASE_RINGS - 1)) as usize);
    }

    #[test]
    fn radius_only_scales_the_sphere() {
        let a = uv_sphere(1.0);
        let b = uv_sphere(2.5);
        assert_eq!(a.triangle_count(), b.triangle_count(), "半径不该改织法");
        for (va, vb) in a.vertices().iter().zip(b.vertices()) {
            assert!((vb.position() - va.position() * 2.5).length() < 1e-5);
            assert!((va.normal() - vb.normal()).length() < 1e-5, "半径不该改法线");
        }
    }

    #[test]
    fn sphere_rejects_degenerate_radius() {
        assert!(uv_sphere(0.0).is_empty());
        assert!(uv_sphere(-1.0).is_empty());
        assert!(uv_sphere(f32::NAN).is_empty());
    }

    #[test]
    fn plane_is_one_quad_at_z() {
        let mesh = plane(3.0, -0.5);
        // 图元只给形状：4 个顶点、2 个三角形、1 个四边面；切多细是 `subdivide` 的事。
        assert_eq!(mesh.vertices().len(), 4);
        assert_eq!(mesh.triangle_count(), 2);
        assert_eq!(mesh.quad_count(), 1);
        assert_eq!(mesh.indices().len(), 6);
        for v in mesh.vertices() {
            // `11` §一：地面是 `Z = z` 的 XY 平面，高度落在 `z`。
            assert!((v.position().z + 0.5).abs() < 1e-6, "整块面必须在同一高度上");
            assert!(v.position().x.abs() <= 3.0 + 1e-6 && v.position().y.abs() <= 3.0 + 1e-6);
            assert!((v.normal() - Vec3::Z).length() < 1e-6);
            assert!((0.0..=1.0).contains(&v.uv0().x) && (0.0..=1.0).contains(&v.uv0().y));
        }
        // uv 铺满：两个极端角 (0,0) 与 (1,1) 都在。
        let uvs: Vec<(f32, f32)> = mesh.vertices().iter().map(|v| (v.uv0().x, v.uv0().y)).collect();
        assert!(uvs.contains(&(0.0, 0.0)) && uvs.contains(&(1.0, 1.0)));
        // 绕序从上方（`+Z`）看逆时针：第一个三角形的边向量叉积指向 `+Z`。
        let t = mesh.triangle(0).unwrap();
        assert!((t[1] - t[0]).cross(t[2] - t[0]).z > 0.0, "第一块必须朝上");
        // 面积守恒：2 × 3 = 36 平方米（细分前后都不该变，`ops` 的测试也钉这条）。
        let area: f32 = (0..mesh.triangle_count())
            .map(|i| {
                let t = mesh.triangle(i).unwrap();
                (t[1] - t[0]).cross(t[2] - t[0]).length() * 0.5
            })
            .sum();
        assert!((area - 36.0).abs() < 1e-3, "面积不对：{area}");
    }

    #[test]
    fn plane_rejects_degenerate_parameters() {
        assert!(plane(0.0, 0.0).is_empty());
        assert!(plane(-1.0, 0.0).is_empty());
        assert!(plane(f32::NAN, 0.0).is_empty());
        assert!(plane(2.0, f32::INFINITY).is_empty());
    }

    #[test]
    fn cube_is_twelve_triangles_and_six_quads() {
        let mesh = cube(1.0);
        // 硬边：6 面 × 4 角 = 24 个顶点；三角 12；四边面 6。
        assert_eq!(mesh.vertices().len(), 24);
        assert_eq!(mesh.triangle_count(), 12);
        assert_eq!(mesh.quad_count(), 6);
        // 每个面的法线必须是某个世界轴，且该面上四个角共享同一法线。
        for face in 0..6 {
            let n = mesh.vertices()[face * 4].normal();
            let axis = [n.x.abs(), n.y.abs(), n.z.abs()];
            assert_eq!(axis.iter().filter(|a| **a > 0.99).count(), 1, "面法线必须对齐世界轴：{n:?}");
            for v in &mesh.vertices()[face * 4..face * 4 + 4] {
                assert!((v.normal() - n).length() < 1e-6, "同一个面内法线必须一致");
                assert!(v.tangent().dot(n).abs() < 1e-6, "切线必须与法线垂直");
            }
        }
        // 面积：6 个 2×2 的面 = 24；绕序从外面看逆时针（面积向量朝外）。
        let mut area = 0.0;
        for i in 0..mesh.triangle_count() {
            let [a, b, c] = mesh.triangle(i).unwrap();
            let cross = (b - a).cross(c - a);
            area += cross.length() * 0.5;
            assert!(cross.dot((a + b + c) * (1.0 / 3.0)) > 0.0, "第 {i} 个三角形朝里");
        }
        assert!((area - 24.0).abs() < 1e-3);
        assert!((mesh.bounds().min + Vec3::ONE).length() < 1e-6);
        assert!((mesh.bounds().max - Vec3::ONE).length() < 1e-6);
    }

    #[test]
    fn pyramid_has_a_square_base_and_an_apex() {
        let mesh = pyramid(1.5, 4.0);
        // 底 2 三角 + 侧 4 三角；底面 1 个四边面；硬边 4 + 4 × 3 = 16 个顶点。
        assert_eq!(mesh.triangle_count(), 6);
        assert_eq!(mesh.quad_count(), 1);
        assert_eq!(mesh.vertices().len(), 16);
        let b = mesh.bounds();
        assert!((b.min.z).abs() < 1e-6, "底面必须落在 z = 0");
        assert!((b.max.z - 4.0).abs() < 1e-6, "顶点应该在 z = height");
        assert!((b.max.x - 1.5).abs() < 1e-6 && (b.min.y + 1.5).abs() < 1e-6);
        // 底面朝下（法线 `−Z`），四个侧面朝外**上方**（法线 z 分量为正）：顶点在底面上方，
        // 侧面自然朝上。
        // 朝外判定以包围盒中心为参考点：底面三角形的重心正好在 z = 0，用原点判会得 0。
        let center = (b.min + b.max) * 0.5;
        let mut side_tris = 0;
        for i in 0..mesh.triangle_count() {
            let [a, b2, c] = mesh.triangle(i).unwrap();
            let cross = (b2 - a).cross(c - a);
            assert!(cross.length() > 1e-6, "第 {i} 个三角形退化");
            assert!(cross.dot((a + b2 + c) * (1.0 / 3.0) - center) > 0.0, "第 {i} 个三角形朝里");
            if cross.z > 0.1 {
                side_tris += 1;
            }
        }
        assert_eq!(side_tris, 4, "四个侧面必须朝外上方");
        // 面积 = 底 (2h)² + 4 × 单侧三角形。
        let h = 1.5f32;
        let slant = (h * h + 16.0).sqrt();
        let expect = (2.0 * h) * (2.0 * h) + 4.0 * h * slant;
        let area: f32 = (0..mesh.triangle_count())
            .map(|i| {
                let [a, b2, c] = mesh.triangle(i).unwrap();
                (b2 - a).cross(c - a).length() * 0.5
            })
            .sum();
        assert!((area - expect).abs() < 1e-2, "面积 {area} 应为 {expect}");
    }

    #[test]
    fn base_cylinder_is_sixteen_sided() {
        let mesh = cylinder(1.0, 2.0);
        // 侧 2 × 16 + 盖 2 × 16 = 64 三角；侧面 16 个四边面。
        assert_eq!(mesh.triangle_count(), 64);
        assert_eq!(mesh.quad_count(), BASE_SIDES as usize);
        let b = mesh.bounds();
        assert!((b.max.z - 2.0).abs() < 1e-5 && (b.min.z + 2.0).abs() < 1e-5);
        // 半径：除两端盖中心点外，所有顶点到轴的距离都是 1（接线上的点也一样）。
        for v in mesh.vertices() {
            let r = (v.position().x * v.position().x + v.position().y * v.position().y).sqrt();
            if r > 1e-6 {
                assert!((r - 1.0).abs() < 1e-5, "顶点离轴太远/太近：{r}");
            }
        }
        // 侧面法线沿径向；盖子法线 `±Z`。
        let mut side = 0;
        let mut cap = 0;
        for v in mesh.vertices() {
            let n = v.normal();
            if n.z.abs() > 0.99 {
                cap += 1;
            } else {
                let p = v.position();
                let radial = Vec3::new(p.x, p.y, 0.0).normalized();
                assert!((n - radial).length() < 1e-5, "侧面法线必须沿径向");
                assert!(v.tangent().dot(n).abs() < 1e-5, "切线必须与法线垂直");
                side += 1;
            }
        }
        assert_eq!(side, 2 * (BASE_SIDES as usize + 1), "侧面两圈（含接缝）");
        // 每端盖 = 一圈 rim（含接缝）+ 1 个中心点 → `2 × (n + 1) + 2`。
        assert_eq!(cap, 2 * (BASE_SIDES as usize + 1) + 2, "两端盖各一圈 + 中心点");
        // 绕序：每个三角形都朝外。
        for i in 0..mesh.triangle_count() {
            let [a, b2, c] = mesh.triangle(i).unwrap();
            let cross = (b2 - a).cross(c - a);
            let centroid = (a + b2 + c) * (1.0 / 3.0);
            // 盖子中心点与轴重合，用「法线朝外」这一条统一判：叉积与该三角所在面法线同向。
            let outward = if centroid.z.abs() < 1.0 { Vec3::new(centroid.x, centroid.y, 0.0) } else { Vec3::new(0.0, 0.0, centroid.z.signum()) };
            assert!(cross.dot(outward) > 0.0, "第 {i} 个三角形朝里");
        }
    }

    #[test]
    fn closed_shapes_reject_degenerate_parameters() {
        assert!(cube(0.0).is_empty());
        assert!(cube(f32::NAN).is_empty());
        assert!(pyramid(1.0, 0.0).is_empty());
        assert!(pyramid(-1.0, 1.0).is_empty());
        assert!(cylinder(0.0, 1.0).is_empty());
        assert!(cylinder(1.0, -1.0).is_empty());
        assert!(cylinder_mesh(1.0, 1.0, 2).is_empty());
    }

    #[test]
    fn density_only_changes_tessellation_not_shape() {
        // 球：改织法不改半径；圆柱：改边数不改半径与高度——形状参数与织法参数互不影响。
        let coarse = uv_sphere(1.0);
        let fine = sphere_mesh(Vec3::ZERO, 1.0, 32, 24);
        assert!(fine.triangle_count() > coarse.triangle_count());
        for v in fine.vertices() {
            assert!((v.position().length() - 1.0).abs() < 1e-5);
        }
        let c16 = cylinder(1.0, 1.0);
        let c64 = cylinder_mesh(1.0, 1.0, 64);
        assert!(c64.triangle_count() > c16.triangle_count());
        assert!((c16.bounds().max.z - c64.bounds().max.z).abs() < 1e-6);
        assert!((c16.bounds().max.x - c64.bounds().max.x).abs() < 1e-6);
    }
}
