//! 集合运算（大模块 13）：去重、交并差、成员判断。
//!
//! 输入按值语义当"多重集合"，输出一律升序去重（与 NumPy `unique/union1d` 一致）；
//! 比较用 `total_cmp`，NaN 视作同一个值排在最末。

use crate::sort::{argsort, search_sorted};

/// 把 `-0.0` 规范成 `+0.0`：`total_cmp` 会把两者排成不同值，违反「按值语义」。
fn canonical(value: f64) -> f64 {
    if value == 0.0 {
        0.0
    } else {
        value
    }
}

/// 升序去重。
pub fn unique(values: &[f64]) -> Vec<f64> {
    let mut sorted: Vec<f64> = values.iter().map(|&value| canonical(value)).collect();
    sorted.sort_by(f64::total_cmp);
    sorted.dedup_by(|lhs, rhs| lhs.total_cmp(rhs).is_eq());
    sorted
}

/// 并集。
pub fn union(lhs: &[f64], rhs: &[f64]) -> Vec<f64> {
    let mut joined = Vec::with_capacity(lhs.len() + rhs.len());
    joined.extend_from_slice(lhs);
    joined.extend_from_slice(rhs);
    unique(&joined)
}

/// 交集。
pub fn intersection(lhs: &[f64], rhs: &[f64]) -> Vec<f64> {
    let left = unique(lhs);
    let right = unique(rhs);
    let mut out = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < left.len() && j < right.len() {
        match left[i].total_cmp(&right[j]) {
            core::cmp::Ordering::Less => i += 1,
            core::cmp::Ordering::Greater => j += 1,
            core::cmp::Ordering::Equal => {
                out.push(left[i]);
                i += 1;
                j += 1;
            }
        }
    }
    out
}

/// 差集 `lhs - rhs`。
pub fn difference(lhs: &[f64], rhs: &[f64]) -> Vec<f64> {
    let right = unique(rhs);
    unique(lhs)
        .into_iter()
        .filter(|value| {
            let probe = canonical(*value);
            let at = search_sorted(&right, probe);
            right.get(at).is_none_or(|&v| v.total_cmp(&probe).is_ne())
        })
        .collect()
}

/// 对称差。
pub fn symmetric_difference(lhs: &[f64], rhs: &[f64]) -> Vec<f64> {
    let mut out = difference(lhs, rhs);
    out.extend(difference(rhs, lhs));
    unique(&out)
}

/// 成员判断：`rhs` 中是否含有 `lhs` 的每个值（等价 NumPy `in1d`）。
pub fn in1d(lhs: &[f64], rhs: &[f64]) -> Vec<bool> {
    let pool = unique(rhs);
    lhs.iter()
        .map(|value| {
            let probe = canonical(*value);
            let at = search_sorted(&pool, probe);
            pool.get(at).is_some_and(|&v| v.total_cmp(&probe).is_eq())
        })
        .collect()
}

/// 是否子集（去重后判断）。
pub fn is_subset(lhs: &[f64], rhs: &[f64]) -> bool {
    in1d(&unique(lhs), rhs).into_iter().all(|hit| hit)
}

/// 各值首次出现的位置（配合 [`unique`] 使用，可还原原始顺序）。
pub fn first_index(values: &[f64]) -> Vec<usize> {
    let order = argsort(values);
    let mut out = Vec::new();
    let mut cursor: Option<f64> = None;
    let mut best = usize::MAX;
    for &index in &order {
        let value = canonical(values[index]);
        match cursor {
            Some(current) if current.total_cmp(&value).is_eq() => {
                best = best.min(index);
            }
            _ => {
                if cursor.is_some() {
                    out.push(best);
                }
                cursor = Some(value);
                best = index;
            }
        }
    }
    if cursor.is_some() {
        out.push(best);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_and_set_ops() {
        assert_eq!(unique(&[3.0, 1.0, 3.0, 2.0]), vec![1.0, 2.0, 3.0]);
        assert_eq!(union(&[1.0, 2.0], &[2.0, 3.0]), vec![1.0, 2.0, 3.0]);
        assert_eq!(intersection(&[1.0, 2.0], &[2.0, 3.0]), vec![2.0]);
        assert_eq!(difference(&[1.0, 2.0], &[2.0, 3.0]), vec![1.0]);
        assert_eq!(
            symmetric_difference(&[1.0, 2.0], &[2.0, 3.0]),
            vec![1.0, 3.0]
        );
    }

    #[test]
    fn membership_and_first_index() {
        assert_eq!(in1d(&[1.0, 4.0], &[1.0, 2.0]), vec![true, false]);
        assert!(is_subset(&[1.0], &[1.0, 2.0]));
        assert!(!is_subset(&[5.0], &[1.0, 2.0]));
        assert_eq!(first_index(&[8.0, 4.0, 8.0, 4.0]), vec![1, 0]);
        // -0.0 与 +0.0 是同一个值（total_cmp 会区分两者，集合运算须先规范化）。
        assert_eq!(unique(&[-0.0, 0.0, 1.0]), vec![0.0, 1.0]);
        assert_eq!(in1d(&[-0.0], &[0.0]), vec![true]);
        assert_eq!(in1d(&[0.0], &[-0.0]), vec![true]);
        assert!(difference(&[-0.0], &[0.0]).is_empty());
        assert_eq!(first_index(&[0.0, -0.0]), vec![0]);
    }
}
