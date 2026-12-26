//! `geom23_math`：图形数学库（家族第二稳定枢纽）。
//!
//! # 定位
//!
//! 只做"数"的那一层：数组、线代、统计、随机、三维变换。**不含**任何渲染、场景、
//! 平台、IO 概念——需要那些东西的 crate 应当去用对应的能力层，而不是把它们塞进数学库
//! （判据见 `00_doc/00_契约.md` §9 与 `00_doc/需求与目标/02_安全性保障.md`）。
//!
//! # 依赖口径
//!
//! - **算法全部自研**：不引入 `ndarray` / `nalgebra` / `rand` / `noise` 之类；唯一第三方依赖
//!   `multiversion` 仅用于 `render_f32` 的运行时分发宏（2026-12-26 拍板例外，
//!   见 `00_doc/需求与目标/02_安全性保障.md`），`#![forbid(unsafe_code)]` 保持不变。
//! - **只依赖 `l0_geom23_contracts`**，且只取 `base` 里的通用量（`Point3D / Vector3 / Quat /
//!   BBox3D / Ray3D` 等）。这样"一个名词一处定义"（§10-12）成立：四元数只有
//!   `contracts::base::Quat` 一份，数学库补的是"怎么算"，不是"再定义一遍"。
//!
//! # 目录与 `数学库.md` 的对应
//!
//! `src` 按「`NN_` 序号 + 大分类」建文件夹，文件夹里再按 `NN_` 序号拆文件；
//! `lib.rs` 用 `#[path]` 让物理路径与对外模块名解耦（与 `l0_geom23_contracts` 一致）。
//!
//! | 文件夹 | 大分类（`数学库.md` 序号） | 对外模块 |
//! | --- | --- | --- |
//! | `00_base` | 公共底座（错误、容差） | [`error`] |
//! | `01_dtype` | 1 数据类型 | [`dtype`] |
//! | `02_array` | 2 数组本体 | [`array`](mod@array) |
//! | `03_create` | 3 数组构造 | [`create`] |
//! | `04_shape` | 4 形状操作 | [`shape`] [`broadcast`] [`join`] |
//! | `05_index` | 5 索引与切片 | [`slice`](mod@slice) [`mask`] |
//! | `06_ufunc` | 6 逐元素运算 | [`ufunc`] [`arith`] |
//! | `07_mathfn` | 7 数学函数 | [`elemwise`] [`trig`] [`explog`] [`special`] |
//! | `08_logic` | 8 逻辑与位运算 | [`logic`] [`bits`] |
//! | `09_stats` | 9 统计 | [`reduce`] [`stats`] |
//! | `10_linalg` | 10 线性代数 | [`mat`] [`decompose`] [`vec2`] [`affine2d`] |
//! | `11_random` | 12 随机数 | [`rng`] [`noise`] |
//! | `12_sort` | 14 排序与查找 | [`sort`] |
//! | `13_set` | 15 集合运算 | [`set`] |
//! | `14_backend` | 17 计算后端（内部，不对外） | `backend` |
//! | `15_xform3d` | 18 三维变换（独立模块） | [`transform`] [`quat3`] [`projection`] [`bbox`] [`bvh`] [`curve`] |
//! | `16_complex` | 补件：复数标量（FFT / 求根的前置） | [`complex`] |
//! | `17_fft` | 11 傅里叶变换 | [`fft`] |
//! | `18_polynomial` | 13 多项式 | [`polynomial`] |
//! | `19_io` | 16 输入输出（仅内存字节流） | [`npy`] |
//! | `20_color` | 补件：颜色（sRGB 传递函数 / 亮度 / HSV·HSL / 渐变档位与求值 / 十六进制色 `srgb_hex`） | [`transfer`] [`color`] |
//! | `21_render_f32` | 补件：渲染热路径 f32 批量数学（不改 f64 交换口径） | [`render_f32`] |
//!
//! 18 个大分类已全部落地：傅里叶、多项式、输入输出三项原先按 `数学库.md` 后置，
//! 现按"数学模块全部完成"的口径补齐；其中输入输出只做 **内存 ↔ `.npy` 字节流**，
//! 落盘仍归 `l5_geom23_io`（§10「文件访问只经 `fs`」）。
//! 颜色两块按 `01_设计方案.md`「颜色归 `l1_geom23_math`」补齐，收拢上层原先各留一份的 sRGB 曲线。
//!
//! # 可用性收尾（2026-12-26）
//!
//! - 切片：`slice::Slice` 带 `reverse` 字段（`rev_all` / `rev_range` / `stepped_rev` / `reversed`），
//!   拷贝版 `indices()` 与零拷贝 `Array::slice_view`（`StridedView` 步长 `isize`）都支持负步长。
//! - 曲线：`curve::ArcLengthTable` 提供弧长参数化（`t_at_length` / `length_at_t`）。
//! - 线代：`decompose::svd` 用单边 Jacobi（不形成 `AᵀA`，小奇异值保相对精度）；`lu` 奇异判定
//!   与 `eigen_symmetric` 收敛阈值都相对 `max|A|`，整体缩放不改变可解性与收敛。
//! - 变换：矩阵本体只在契约 `space::AffineTransform` 定义一份，本库 `transform::Transform`
//!   是它的转出别名；TRS 结构体叫 `Trs`，`to_affine` / `from_affine` 与契约矩阵互转。
//!
//! # 家族约定
//!
//! 右手 / Y 上 / 正面 +Z（相机看 −Z）/ 米 / 角度制；矩阵行主序、行向量左乘 `p' = p * M`、
//! 平移在最后一行；四元数 `(w, x, y, z)` Hamilton。详见 `00_doc/00_契约.md` §2。

#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// 通用量（点/向量/四元数/颜色/包围盒）的真值来源：直接转出契约层的 `base`。
///
/// 用 `geom23_math::base::Quat` 与用 `geom23_contracts::base::Quat` 是同一个类型。
pub use geom23_contracts::base;

#[path = "00_base/01_error.rs"]
pub mod error;
#[path = "01_dtype/01_dtype.rs"]
pub mod dtype;

#[path = "02_array/01_array.rs"]
pub mod array;
#[path = "03_create/01_create.rs"]
pub mod create;

#[path = "04_shape/01_shape.rs"]
pub mod shape;
#[path = "04_shape/02_broadcast.rs"]
pub mod broadcast;
#[path = "04_shape/03_join.rs"]
pub mod join;

#[path = "05_index/01_slice.rs"]
pub mod slice;
#[path = "05_index/02_mask.rs"]
pub mod mask;

#[path = "06_ufunc/01_ufunc.rs"]
pub mod ufunc;
#[path = "06_ufunc/02_arith.rs"]
pub mod arith;

#[path = "07_mathfn/01_elemwise.rs"]
pub mod elemwise;
#[path = "07_mathfn/02_trig.rs"]
pub mod trig;
#[path = "07_mathfn/03_explog.rs"]
pub mod explog;
#[path = "07_mathfn/04_special.rs"]
pub mod special;

#[path = "08_logic/01_logic.rs"]
pub mod logic;
#[path = "08_logic/02_bits.rs"]
pub mod bits;

#[path = "09_stats/01_reduce.rs"]
pub mod reduce;
#[path = "09_stats/02_stats.rs"]
pub mod stats;

#[path = "10_linalg/01_mat.rs"]
pub mod mat;
#[path = "10_linalg/02_decompose.rs"]
pub mod decompose;
#[path = "10_linalg/03_vec2.rs"]
pub mod vec2;
#[path = "10_linalg/04_affine2d.rs"]
pub mod affine2d;

#[path = "11_random/01_rng.rs"]
pub mod rng;
#[path = "11_random/02_noise.rs"]
pub mod noise;

#[path = "12_sort/01_sort.rs"]
pub mod sort;
#[path = "13_set/01_set.rs"]
pub mod set;

#[path = "14_backend/01_backend.rs"]
pub(crate) mod backend;

#[path = "15_xform3d/01_transform.rs"]
pub mod transform;
#[path = "15_xform3d/02_quat.rs"]
pub mod quat3;
#[path = "15_xform3d/03_projection.rs"]
pub mod projection;
#[path = "15_xform3d/04_bbox.rs"]
pub mod bbox;
#[path = "15_xform3d/06_bvh.rs"]
pub mod bvh;
#[path = "15_xform3d/05_curve.rs"]
pub mod curve;

#[path = "16_complex/01_complex.rs"]
pub mod complex;
#[path = "17_fft/01_fft.rs"]
pub mod fft;
#[path = "18_polynomial/01_polynomial.rs"]
pub mod polynomial;
#[path = "19_io/01_npy.rs"]
pub mod npy;

#[path = "20_color/01_transfer.rs"]
pub mod transfer;
#[path = "20_color/02_color.rs"]
pub mod color;

#[path = "21_render_f32/01_render_f32.rs"]
pub mod render_f32;

#[cfg(test)]
mod base_identity {
    //! 依赖口径的编译期证据：通用量只有 `contracts::base` 一份，`math` 只转出不复写
    //! （`00_doc/00_契约.md` §10-12 / §10-13）。

    #[test]
    fn base_types_are_the_contracts_types() {
        // 同一个类型才可能这样互相赋值；若 math 自己另写一份，这里直接编译不过。
        let point: crate::base::Point3D = geom23_contracts::base::Point3D::default();
        let vector: geom23_contracts::base::Vector3 = crate::base::Vector3::default();
        let quat: crate::base::Quat = geom23_contracts::base::Quat::default();
        assert_eq!((point.x, point.y, point.z), (0.0, 0.0, 0.0));
        assert_eq!((vector.x, vector.y, vector.z), (0.0, 0.0, 0.0));
        assert_eq!((quat.w, quat.x, quat.y, quat.z), (1.0, 0.0, 0.0, 0.0));

        // 函数签名跨两库互通，证明没有第二条定义。
        fn takes_contract_quat(value: geom23_contracts::base::Quat) -> f64 {
            value.w
        }
        fn math_quat() -> crate::base::Quat {
            crate::base::Quat::default()
        }
        assert_eq!(takes_contract_quat(math_quat()), 1.0);

        let bbox: crate::base::BBox3D = geom23_contracts::base::BBox3D::default();
        let ray: geom23_contracts::base::Ray3D = crate::base::Ray3D {
            origin: bbox.min,
            direction: crate::base::Vector3 {
                x: 0.0,
                y: 0.0,
                z: -1.0,
            },
        };
        assert_eq!(ray.direction.z, -1.0, "相机看向 −Z（§2.1）");
    }
}
