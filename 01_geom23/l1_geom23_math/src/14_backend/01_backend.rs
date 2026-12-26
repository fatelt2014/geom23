//! 内部计算后端（`数学库.md` 第 17 项）：SIMD / BLAS 换道口，**不对外暴露**。
//!
//! 定位：所有逐元素驱动（`06_ufunc`）与归约（`09_stats`）在块足够大时可换道到
//! SIMD 内核；本文件只提供"选哪条道 + 是否可用"的判定与一个标量兜底实现。
//! 对外 API 一律不出现 `Backend`，避免上层按后端写分支——换道是库内部决定的事。

/// 计算后端。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Backend {
    /// 纯标量循环（任何平台可用）。
    Scalar,
    /// SIMD 内核（AVX2 / NEON，按目标特性编译期确定）。
    Simd,
}

/// 后端能力描述，供性能面板标注"这一帧走的哪条道"。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BackendCaps {
    /// 选中的后端。
    pub(crate) backend: Backend,
    /// 单条 SIMD 指令处理的元素数（标量为 1）。
    pub(crate) lanes: usize,
}

/// 编译期判定可用后端：开了 `avx2` / `neon` 特性就走 SIMD，否则标量兜底。
pub(crate) fn detect() -> Backend {
    if cfg!(any(target_feature = "avx2", target_feature = "neon")) {
        Backend::Simd
    } else {
        Backend::Scalar
    }
}

/// 当前后端能力。
pub(crate) fn caps() -> BackendCaps {
    let backend = detect();
    BackendCaps {
        backend,
        lanes: match backend {
            Backend::Simd => 4,
            Backend::Scalar => 1,
        },
    }
}

/// 块内一元映射：SIMD 道走自动向量化友好写法，标量道逐元素。
///
/// 当前 SIMD 道也是同一份循环——Rust 的迭代器在 `-C target-feature=+avx2`
/// 下会自动向量化，手工 intrinsics 等到性能面板真的量出收益再加（`数学库.md` 的"后置"口径）。
pub(crate) fn map_unary_block(data: &mut [f64], op: fn(f64) -> f64) {
    match detect() {
        Backend::Simd | Backend::Scalar => {
            for slot in data.iter_mut() {
                *slot = op(*slot);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caps_is_consistent_with_detect() {
        let caps = caps();
        assert_eq!(caps.backend, detect());
        assert!(caps.lanes >= 1);
    }

    #[test]
    fn block_map_matches_scalar() {
        let mut data = vec![1.0, 4.0, 9.0];
        map_unary_block(&mut data, f64::sqrt);
        assert_eq!(data, vec![1.0, 2.0, 3.0]);
    }
}
