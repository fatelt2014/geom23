//! 排序与查找（大模块 12）：原地排序、下标排序、top-k、二分。
//!
//! 一律用 `f64::total_cmp`（NaN 排在最后），不用 `partial_cmp`——后者遇到 NaN 会 panic
//! 或给出不确定顺序，渲染数据里出现 NaN 时不能让面板跟着崩。

/// 升序排序，返回是否发生过交换（供"已排序就跳过"的热路径判断）。
pub fn sort(values: &mut [f64]) -> bool {
    let was_sorted = is_sorted(values);
    values.sort_by(f64::total_cmp);
    !was_sorted
}

/// 是否升序。
pub fn is_sorted(values: &[f64]) -> bool {
    values
        .windows(2)
        .all(|pair| pair[0].total_cmp(&pair[1]).is_le())
}

/// 下标排序：返回使 `values[i]` 升序的下标序列（等价 NumPy `argsort`）。
pub fn argsort(values: &[f64]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_by(|&lhs, &rhs| values[lhs].total_cmp(&values[rhs]));
    order
}

/// 降序排序。
pub fn sort_desc(values: &mut [f64]) {
    values.sort_by(|lhs, rhs| rhs.total_cmp(lhs));
}

/// 第 k 小元素（k 从 0 起）；`k` 越界返回 `None`。
pub fn nth_smallest(values: &[f64], k: usize) -> Option<f64> {
    if k >= values.len() {
        return None;
    }
    let mut scratch = values.to_vec();
    scratch.select_nth_unstable_by(k, f64::total_cmp);
    Some(scratch[k])
}

/// top-k（降序，长度 `min(k, len)`）。
pub fn topk(values: &[f64], k: usize) -> Vec<f64> {
    let mut scratch = values.to_vec();
    scratch.sort_by(|lhs, rhs| rhs.total_cmp(lhs));
    scratch.truncate(k.min(scratch.len()));
    scratch
}

/// 二分插入位置：返回第一个 `values[i] >= needle` 的下标（等价 NumPy `searchsorted(side='left')`）。
pub fn search_sorted(values: &[f64], needle: f64) -> usize {
    values.partition_point(|&v| v.total_cmp(&needle).is_lt())
}

/// 二分插入位置（右侧）：第一个 `values[i] > needle`。
pub fn search_sorted_right(values: &[f64], needle: f64) -> usize {
    values.partition_point(|&v| v.total_cmp(&needle).is_le())
}

/// 精确二分查找；要求 `values` 已升序。
pub fn binary_search(values: &[f64], needle: f64) -> Option<usize> {
    let at = search_sorted(values, needle);
    values.get(at).and_then(|&v| {
        if v.total_cmp(&needle).is_eq() {
            Some(at)
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorting_variants() {
        let mut v = vec![3.0, 1.0, 2.0, f64::NAN];
        assert!(sort(&mut v));
        assert!(v[3].is_nan());
        assert_eq!(&v[..3], &[1.0, 2.0, 3.0]);
        assert!(!sort(&mut v));

        let args = argsort(&[30.0, 10.0, 20.0]);
        assert_eq!(args, vec![1, 2, 0]);
        assert_eq!(nth_smallest(&[5.0, 1.0, 3.0], 1), Some(3.0));
        assert_eq!(nth_smallest(&[5.0], 3), None);
        assert_eq!(topk(&[1.0, 9.0, 4.0], 2), vec![9.0, 4.0]);
    }

    #[test]
    fn searching() {
        let sorted = [1.0, 2.0, 2.0, 5.0];
        assert_eq!(search_sorted(&sorted, 2.0), 1);
        assert_eq!(search_sorted_right(&sorted, 2.0), 3);
        assert_eq!(binary_search(&sorted, 2.0), Some(1));
        assert_eq!(binary_search(&sorted, 3.0), None);
    }
}
