//! 探针清单：有哪些 API 要跑、各跑多少次、怎么调。
//!
//! 一条 = 一个 `fn() -> Case`。`fn` 指针无捕获，所以共享输入走 [`std::sync::OnceLock`]
//! （`zeros` / `eye` 这类只在第一次算，之后复用；1e7 次里摊 1 次可忽略）。
//!
//! 三档密度，别混：
//! - **常驻**：每个模块至少一条，代表该模块的主路径（本文件，35 条）；
//! - **待铺**：`03_coverage` 报出的未覆盖项，用它的 `--emit` 出模板再补；
//! - **不适用**：trait 方法要 provider 才能调（`SurfaceProvider` 等），探针不做，
//!   归各库自己的集成测试。
//!
//! 两条纪律（实测踩出来的）：
//! 1. 输入一律过 [`probe::keep`]，否则常量折叠会把读数打到 0.00 ns；
//! 2. 探针只判「跑通了没、多久」，**不验业务语义**——语义归各库单测。

use std::sync::OnceLock;

use geom23_math::array::Array;
use geom23_math::base::{Point3D, Vector3};

use crate::args::Args;
use crate::probe::{self, Case, Probe};

/// 一条探针的定义。
pub struct CaseDef {
    /// 归属的库，如 `math`。
    pub lib: &'static str,
    /// API 名，与 `02_API` 清单逐字一致（带模块前缀）。
    pub name: &'static str,
    /// 未指定 `--repeat` 时跑多少次。
    pub repeat: u64,
    /// 怎么调：一次调用，返回成败。
    pub call: fn() -> Case,
}

/// 纯标量（约 ns 级）：1e7 次才够稳。
const SCALAR: u64 = 10_000_000;
/// 带一次小分配（Vec / 8x8 数组，约百 ns 级）：1e5 次。
const SMALL: u64 = 100_000;
/// 重活（LU 分解 / npy 编码，约几十 µs）：1e3 次。
const HEAVY: u64 = 10_000;
/// 毫秒级 API 的循环次数，等渲染 / 布局的探针进来再用。
#[allow(dead_code)]
const COARSE: u64 = 1;

/// 全部探针。新增一条 = 加一个 `fn` + 这里加一行。
pub const CASES: &[CaseDef] = &[
    CaseDef {
        lib: "math",
        name: "error::approx_eq",
        repeat: SCALAR,
        call: error_approx_eq,
    },
    CaseDef {
        lib: "math",
        name: "error::approx_eq_eps",
        repeat: SCALAR,
        call: error_approx_eq_eps,
    },
    CaseDef {
        lib: "math",
        name: "dtype::to_f32",
        repeat: SMALL,
        call: dtype_to_f32,
    },
    CaseDef {
        lib: "math",
        name: "dtype::to_i64(NaN)",
        repeat: 1,
        call: dtype_to_i64_nan,
    },
    CaseDef {
        lib: "math",
        name: "create::zeros",
        repeat: SMALL,
        call: create_zeros,
    },
    CaseDef {
        lib: "math",
        name: "create::eye",
        repeat: SMALL,
        call: create_eye,
    },
    CaseDef {
        lib: "math",
        name: "shape::ravel_index",
        repeat: SCALAR,
        call: shape_ravel_index,
    },
    CaseDef {
        lib: "math",
        name: "broadcast::broadcast_shapes",
        repeat: SMALL,
        call: broadcast_shapes,
    },
    CaseDef {
        lib: "math",
        name: "join::concatenate",
        repeat: SMALL,
        call: join_concatenate,
    },
    CaseDef {
        lib: "math",
        name: "slice::take_axis",
        repeat: SMALL,
        call: slice_take_axis,
    },
    CaseDef {
        lib: "math",
        name: "mask::nonzero_flat",
        repeat: SMALL,
        call: mask_nonzero_flat,
    },
    CaseDef {
        lib: "math",
        name: "ufunc::backend_label",
        repeat: SCALAR,
        call: ufunc_backend_label,
    },
    CaseDef {
        lib: "math",
        name: "arith::add",
        repeat: SMALL,
        call: arith_add,
    },
    CaseDef {
        lib: "math",
        name: "elemwise::abs",
        repeat: SMALL,
        call: elemwise_abs,
    },
    CaseDef {
        lib: "math",
        name: "trig::sin",
        repeat: SMALL,
        call: trig_sin,
    },
    CaseDef {
        lib: "math",
        name: "explog::exp",
        repeat: SMALL,
        call: explog_exp,
    },
    CaseDef {
        lib: "math",
        name: "special::erf_scalar",
        repeat: SCALAR,
        call: special_erf,
    },
    CaseDef {
        lib: "math",
        name: "logic::eq",
        repeat: SMALL,
        call: logic_eq,
    },
    CaseDef {
        lib: "math",
        name: "bits::bit_and",
        repeat: SCALAR,
        call: bits_and,
    },
    CaseDef {
        lib: "math",
        name: "reduce::sum",
        repeat: SCALAR,
        call: reduce_sum,
    },
    CaseDef {
        lib: "math",
        name: "stats::mean",
        repeat: SCALAR,
        call: stats_mean,
    },
    CaseDef {
        lib: "math",
        name: "mat::dot",
        repeat: SCALAR,
        call: mat_dot,
    },
    CaseDef {
        lib: "math",
        name: "mat::normalize",
        repeat: SCALAR,
        call: mat_normalize,
    },
    CaseDef {
        lib: "math",
        name: "decompose::solve",
        repeat: HEAVY,
        call: decompose_solve,
    },
    CaseDef {
        lib: "math",
        name: "noise::hash01",
        repeat: SCALAR,
        call: noise_hash01,
    },
    CaseDef {
        lib: "math",
        name: "sort::argsort",
        repeat: SMALL,
        call: sort_argsort,
    },
    CaseDef {
        lib: "math",
        name: "set::unique",
        repeat: SMALL,
        call: set_unique,
    },
    CaseDef {
        lib: "math",
        name: "transform::trs_y",
        repeat: SCALAR,
        call: transform_trs_y,
    },
    CaseDef {
        lib: "math",
        name: "quat3::identity",
        repeat: SCALAR,
        call: quat_identity,
    },
    CaseDef {
        lib: "math",
        name: "projection::camera_basis",
        repeat: SCALAR,
        call: projection_camera_basis,
    },
    CaseDef {
        lib: "math",
        name: "bbox::empty",
        repeat: SCALAR,
        call: bbox_empty,
    },
    CaseDef {
        lib: "math",
        name: "curve::lerp_point",
        repeat: SCALAR,
        call: curve_lerp_point,
    },
    CaseDef {
        lib: "math",
        name: "complex::unit_phase",
        repeat: SCALAR,
        call: complex_unit_phase,
    },
    CaseDef {
        lib: "math",
        name: "fft::next_power_of_two",
        repeat: SCALAR,
        call: fft_next_pow2,
    },
    CaseDef {
        lib: "math",
        name: "polynomial::eval",
        repeat: SCALAR,
        call: polynomial_eval,
    },
    CaseDef {
        lib: "math",
        name: "npy::encode",
        repeat: HEAVY,
        call: npy_encode,
    },
];

/// 按参数筛出要跑的条目并执行。
pub fn run(args: &Args) -> Vec<Probe> {
    CASES
        .iter()
        .filter(|c| args.libs.is_empty() || args.libs.iter().any(|l| l == c.lib))
        .map(|c| probe::run_many(c.lib, c.name, args.repeat.unwrap_or(c.repeat), c.call))
        .collect()
}

/// 只列清单，不跑。
pub fn print_list() {
    let w_lib = CASES.iter().map(|c| c.lib.len()).max().unwrap_or(2);
    let w_name = CASES.iter().map(|c| c.name.len()).max().unwrap_or(3);
    println!(
        "{}  {}  默认次数",
        crate::width::pad("库", w_lib),
        crate::width::pad("API", w_name)
    );
    for c in CASES {
        println!(
            "{}  {}  {}",
            crate::width::pad(c.lib, w_lib),
            crate::width::pad(c.name, w_name),
            c.repeat
        );
    }
    println!("\n合计 {} 条。", CASES.len());
}

// ── 共享输入（只算一次；1e7 次里摊 1 次可忽略） ──────────────────────────

static GRID: OnceLock<Array> = OnceLock::new();
static PAIR: OnceLock<Vec<Array>> = OnceLock::new();
static EYE3: OnceLock<Array> = OnceLock::new();

fn grid() -> &'static Array {
    GRID.get_or_init(|| geom23_math::create::zeros(&[8, 8]))
}

fn pair() -> &'static [Array] {
    PAIR.get_or_init(|| {
        vec![
            geom23_math::create::zeros(&[2, 2]),
            geom23_math::create::zeros(&[2, 2]),
        ]
    })
}

fn eye3() -> &'static Array {
    EYE3.get_or_init(|| geom23_math::create::eye(3))
}

const DATA8: [f64; 8] = [3.0, -1.5, 2.0, 7.0, -4.0, 0.5, 1.0, 9.0];

// ── 各条探针 ────────────────────────────────────────────────────────────

fn error_approx_eq() -> Case {
    let l = probe::keep(1.0f64);
    let r = probe::keep(1.0 + 1e-13);
    if geom23_math::error::approx_eq(l, r) {
        Ok(())
    } else {
        Err("默认容差内判成不近似".to_string())
    }
}

fn error_approx_eq_eps() -> Case {
    let l = probe::keep(1.0f64);
    let r = probe::keep(1.5f64);
    if geom23_math::error::approx_eq_eps(l, r, 1.0) {
        Ok(())
    } else {
        Err("宽容差内判成不近似".to_string())
    }
}

fn dtype_to_f32() -> Case {
    let _ = probe::keep(geom23_math::dtype::to_f32(probe::keep(&DATA8[..])));
    Ok(())
}

fn dtype_to_i64_nan() -> Case {
    let data = [f64::NAN, 1.0];
    // 故意造失败样本：用来看「失败行长什么样」，也验证 err 不中断后续条目。
    geom23_math::dtype::to_i64(probe::keep(&data[..]))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn create_zeros() -> Case {
    probe::keep(geom23_math::create::zeros(probe::keep(&[8usize, 8][..])));
    Ok(())
}

fn create_eye() -> Case {
    probe::keep(geom23_math::create::eye(probe::keep(4usize)));
    Ok(())
}

fn shape_ravel_index() -> Case {
    let idx = probe::keep(&[1usize, 2, 3][..]);
    let shp = probe::keep(&[4usize, 5, 6][..]);
    let linear = geom23_math::shape::ravel_index(idx, shp);
    // 越界由实现方定义（不回 Option），只要算出来就算跑通。
    let _ = probe::keep(linear);
    Ok(())
}

fn broadcast_shapes() -> Case {
    let a = probe::keep(&[4usize, 1][..]);
    let b = probe::keep(&[1usize, 8][..]);
    let _ = probe::keep(geom23_math::broadcast::broadcast_shapes(a, b));
    Ok(())
}

fn join_concatenate() -> Case {
    let _ = probe::keep(geom23_math::join::concatenate(probe::keep(pair()), 0));
    Ok(())
}

fn slice_take_axis() -> Case {
    let picked = probe::keep(&[0usize][..]);
    let _ = probe::keep(geom23_math::slice::take_axis(grid(), 0, picked));
    Ok(())
}

fn mask_nonzero_flat() -> Case {
    probe::keep(geom23_math::mask::nonzero_flat(grid()));
    Ok(())
}

fn ufunc_backend_label() -> Case {
    probe::keep(geom23_math::ufunc::backend_label());
    Ok(())
}

fn arith_add() -> Case {
    let _ = probe::keep(geom23_math::arith::add(grid(), grid()));
    Ok(())
}

fn elemwise_abs() -> Case {
    probe::keep(geom23_math::elemwise::abs(grid()));
    Ok(())
}

fn trig_sin() -> Case {
    probe::keep(geom23_math::trig::sin(grid()));
    Ok(())
}

fn explog_exp() -> Case {
    probe::keep(geom23_math::explog::exp(grid()));
    Ok(())
}

fn special_erf() -> Case {
    probe::keep(geom23_math::special::erf_scalar(probe::keep(0.5f64)));
    Ok(())
}

fn logic_eq() -> Case {
    let _ = probe::keep(geom23_math::logic::eq(grid(), grid()));
    Ok(())
}

fn bits_and() -> Case {
    let a = probe::keep(&[0b1100u64, 0b1010][..]);
    let b = probe::keep(&[0b1010u64, 0b0110][..]);
    probe::keep(geom23_math::bits::bit_and(a, b));
    Ok(())
}

fn reduce_sum() -> Case {
    probe::keep(geom23_math::reduce::sum(probe::keep(&DATA8[..])));
    Ok(())
}

fn stats_mean() -> Case {
    let got = geom23_math::stats::mean(probe::keep(&DATA8[..]));
    match got {
        Some(m) => {
            probe::keep(m);
            Ok(())
        }
        None => Err("非空输入算出了 None".to_string()),
    }
}

fn mat_dot() -> Case {
    let a = probe::keep(Vector3 {
        x: 1.0,
        y: 2.0,
        z: 3.0,
    });
    let b = probe::keep(Vector3 {
        x: 4.0,
        y: 5.0,
        z: 6.0,
    });
    probe::keep(geom23_math::mat::dot(a, b));
    Ok(())
}

fn mat_normalize() -> Case {
    let v = probe::keep(Vector3 {
        x: 3.0,
        y: 4.0,
        z: 0.0,
    });
    match geom23_math::mat::normalize(v) {
        Some(n) => {
            probe::keep(n);
            Ok(())
        }
        None => Err("非退化向量归一化出了 None".to_string()),
    }
}

fn decompose_solve() -> Case {
    let rhs = probe::keep(&[1.0f64, 2.0, 3.0][..]);
    let _ = probe::keep(geom23_math::decompose::solve(eye3(), rhs));
    Ok(())
}

fn noise_hash01() -> Case {
    probe::keep(geom23_math::noise::hash01(
        probe::keep(42u64),
        probe::keep(1i64),
        probe::keep(2i64),
        probe::keep(3i64),
    ));
    Ok(())
}

fn sort_argsort() -> Case {
    probe::keep(geom23_math::sort::argsort(probe::keep(&DATA8[..])));
    Ok(())
}

fn set_unique() -> Case {
    probe::keep(geom23_math::set::unique(probe::keep(&DATA8[..])));
    Ok(())
}

fn transform_trs_y() -> Case {
    let t = probe::keep(Vector3 {
        x: 1.0,
        y: 0.0,
        z: 0.0,
    });
    probe::keep(geom23_math::transform::trs_y(
        t,
        probe::keep(90.0f64),
        probe::keep(2.0f64),
    ));
    Ok(())
}

fn quat_identity() -> Case {
    probe::keep(geom23_math::quat3::identity());
    Ok(())
}

fn projection_camera_basis() -> Case {
    let eye = probe::keep(Point3D {
        x: 0.0,
        y: 0.0,
        z: 5.0,
    });
    let target = probe::keep(Point3D {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    });
    let up = probe::keep(Vector3 {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    });
    match geom23_math::projection::camera_basis(eye, target, up) {
        Some(basis) => {
            probe::keep(basis);
            Ok(())
        }
        None => Err("正常相机配置算出了 None".to_string()),
    }
}

fn bbox_empty() -> Case {
    probe::keep(geom23_math::bbox::empty());
    Ok(())
}

fn curve_lerp_point() -> Case {
    let a = probe::keep(Point3D {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    });
    let b = probe::keep(Point3D {
        x: 10.0,
        y: 0.0,
        z: 0.0,
    });
    probe::keep(geom23_math::curve::lerp_point(a, b, probe::keep(0.25f64)));
    Ok(())
}

fn complex_unit_phase() -> Case {
    probe::keep(geom23_math::complex::unit_phase(probe::keep(0.7f64)));
    Ok(())
}

fn fft_next_pow2() -> Case {
    probe::keep(geom23_math::fft::next_power_of_two(probe::keep(1000usize)));
    Ok(())
}

fn polynomial_eval() -> Case {
    let coefficients = probe::keep(&[1.0f64, -2.0, 0.5, 3.0][..]);
    probe::keep(geom23_math::polynomial::eval(
        coefficients,
        probe::keep(0.7),
    ));
    Ok(())
}

fn npy_encode() -> Case {
    probe::keep(geom23_math::npy::encode(grid()));
    Ok(())
}
