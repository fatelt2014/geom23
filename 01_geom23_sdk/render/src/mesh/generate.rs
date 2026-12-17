// USD 符合性待核：未过契约 §21 三闸
//! 是什么：程序化网格生成：UV 球按目标面数推经纬分段（`sectors × stacks × 2 = faces`）。
//! 参数和返回：MeshData（pos / nrm / uv / idx）；sphere(faces)；sphere_segments(sectors, stacks)。
//! 一般用法：`sphere(10000)` 精确落成 100×50×2 三角形，供贴图球采样与资产落盘。
//! 用在案例：geom23-pipeline 的 raytrace_v2 资产
// 收编：2026-12-15 20:14 由 geom23-pipeline V2 候选区收入 geom23-render（原 raytrace_v2/meshgen.rs，因 `gen` 为 Rust 2024 保留字改名）。

/// 一张可落盘的网格：顶点 `pos/nrm/uv` + 索引。
#[derive(Clone, Debug, PartialEq)]
pub struct MeshData {
    pub pos: Vec<[f32; 3]>,
    pub nrm: Vec<[f32; 3]>,
    pub uv: Vec<[f32; 2]>,
    pub idx: Vec<u32>,
}

impl MeshData {
    /// 三角形数。
    pub fn faces(&self) -> usize {
        self.idx.len() / 3
    }

    /// 整体缩放（法线不变，位置按倍率）：图元的本征尺寸由此落进网格，而不是落进模型矩阵。
    pub fn scaled(&self, factor: f32) -> Self {
        let mut out = self.clone();
        for p in &mut out.pos {
            for k in 0..3 {
                p[k] *= factor;
            }
        }
        out
    }

    /// 位置包围盒 `(min, max)`；空网格返回全零。
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for p in &self.pos {
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        if self.pos.is_empty() {
            (([0.0; 3]), [0.0; 3])
        } else {
            (min, max)
        }
    }
}

/// 立方体：半边 `half`，中心在原点，边长 `2 × half`；每面独立顶点（硬边 + 逐面 UV）。
///
/// 与 `Prim::Cube { half }` 同一份尺寸：改 `half` 只改这张网格，不改任何模型矩阵。
pub fn cube(half: f32) -> MeshData {
    let h = half.max(0.0);
    // 六个面：(法线, 切线方向, 副切线方向)，绕序按「从外面看逆时针」。
    let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        ([-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ];
    let mut pos = Vec::with_capacity(24);
    let mut nrm = Vec::with_capacity(24);
    let mut uv = Vec::with_capacity(24);
    let mut idx = Vec::with_capacity(36);
    for (n, t, b) in faces {
        let base = pos.len() as u32;
        for (su, sv) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            pos.push([
                (n[0] + t[0] * su + b[0] * sv) * h,
                (n[1] + t[1] * su + b[1] * sv) * h,
                (n[2] + t[2] * su + b[2] * sv) * h,
            ]);
            nrm.push(n);
            uv.push([(su + 1.0) * 0.5, (sv + 1.0) * 0.5]);
        }
        idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    MeshData { pos, nrm, uv, idx }
}

/// 平面：局部 `XY` 平面上的一块，半宽 `half`（x 半宽、y 半高），法线 `+Z`。
///
/// 与 `Prim::Plane { half }` 同一份尺寸；改 `half` 只改这张网格。
pub fn plane(half: [f32; 2]) -> MeshData {
    let (hx, hy) = (half[0].max(0.0), half[1].max(0.0));
    let pos = vec![
        [-hx, -hy, 0.0],
        [hx, -hy, 0.0],
        [hx, hy, 0.0],
        [-hx, hy, 0.0],
    ];
    MeshData {
        pos,
        nrm: vec![[0.0, 0.0, 1.0]; 4],
        // UV 左下原点：`V = 0` 在 `-Y` 那一侧。
        uv: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        idx: vec![0, 1, 2, 0, 2, 3],
    }
}

/// 按目标三角形数造 UV 球：自动取最接近的 `sectors × stacks × 2 = faces`。
pub fn sphere(faces: usize) -> MeshData {
    let faces = faces.max(8);
    // 三角形数 = sectors × stacks × 2；从 sqrt 附近向下找能整除 faces/2 的分解，
    // 让 10000 精确落成 100×50×2（而不是近似值）。近球形要求 sectors ≈ 2×stacks。
    let half = faces / 2;
    let start = (half as f64).sqrt().round() as usize;
    let mut best = None;
    for stacks in (2..=start.min(512)).rev() {
        if half % stacks == 0 {
            let sectors = half / stacks;
            if (3..=1024).contains(&sectors) {
                best = Some((sectors, stacks));
                break;
            }
        }
    }
    let (sectors, stacks) = best.unwrap_or_else(|| {
        let s = ((faces as f32 / 2.0).sqrt().round() as usize).clamp(2, 512);
        ((faces / (2 * s)).clamp(3, 1024), s)
    });
    sphere_segments(sectors, stacks)
}

/// 明确分段数的球：顶点 `(sectors+1)*(stacks+1)`，三角形 `sectors*stacks*2`。
pub fn sphere_segments(sectors: usize, stacks: usize) -> MeshData {
    let (sectors, stacks) = (sectors.max(3), stacks.max(2));
    let mut pos = Vec::with_capacity((sectors + 1) * (stacks + 1));
    let mut nrm = Vec::with_capacity((sectors + 1) * (stacks + 1));
    let mut uv = Vec::with_capacity((sectors + 1) * (stacks + 1));
    for stack in 0..=stacks {
        let theta = std::f32::consts::PI * stack as f32 / stacks as f32;
        let (sin_t, cos_t) = theta.sin_cos();
        for sector in 0..=sectors {
            let phi = std::f32::consts::TAU * sector as f32 / sectors as f32;
            let (sin_p, cos_p) = phi.sin_cos();
            let n = [sin_t * cos_p, sin_t * sin_p, cos_t];
            pos.push(n);
            nrm.push(n);
            // UV：u 绕一圈，v 从北极(0)到南极(1)。
            uv.push([sector as f32 / sectors as f32, 1.0 - stack as f32 / stacks as f32]);
        }
    }
    let mut idx = Vec::with_capacity(sectors * stacks * 6);
    let row = sectors + 1;
    for stack in 0..stacks {
        for sector in 0..sectors {
            let a = (stack * row + sector) as u32;
            let b = a + 1;
            let c = a + row as u32;
            let d = c + 1;
            idx.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    MeshData { pos, nrm, uv, idx }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sphere_face_count_close_to_target() {
        let m = sphere(10000);
        assert_eq!(m.faces(), 10000, "面数应精确 10000: {}", m.faces());
    }
}
