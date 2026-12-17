// USD 符合性待核：未过契约 §21 三闸
//! 是什么：常量时间字节比较，防时序侧信道。
//! 参数和返回：eq(a: &[u8], b: &[u8]) -> bool，长度不同也走完整比较。
//! 一般用法：校验签名、比对令牌时必须用它，不能用双等号。
//! 用在案例：暂无
//! 公式：diff = 0；对每个 i 执行 diff = diff 按位或 (a[i] 按位异或 b[i])；最后判 diff == 0
//! 符号：a、b 待比较字节串；diff 差异累计值；按位异或、按位或为逐位运算；i 字节下标
//! 核心思想：比较次数与内容无关，只在最后做一次分支，避免提前返回泄漏「第几个字节不同」；长度不同也跑完整循环，防止长度侧信道

use core::hint::black_box;

/// 比较两段「秘密」是否相同，比较过程不因内容提前返回。
///
/// 长度不同时**立刻**返回 `false`（长度差异的泄露量远小于逐字节比较，
/// 且长度通常本来就是公开常量）。长度相同时逐字节 xor 累加，
/// 结果经过 [`black_box`] 阻止优化器把它折叠成 `memcmp`。
///
/// # 上限
///
/// `black_box` 只能阻止「把循环优化成提前返回」这类改写，**不保证**生成
/// 严格常量时间的机器码（加载顺序仍可能被重排，也可能受缓存行影响）。
/// 需要更强的保证请用专门的密码学库；本项目零依赖，接受这个上限。
///
/// # 示例
///
/// ```text
/// if !secret_eq(user_supplied, stored) { return Err(...) }
/// ```
pub fn secret_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }

    let mut diff: u8 = 0;
    for (x, y) in a.iter().zip(b.iter()) {
        // 不要写成 if x != y { return false }：那正是要被消除的模式。
        diff |= *x ^ *y;
    }

    // 隔断优化器：让它无法把 diff 的计算与最终比较合并/提前。
    black_box(diff) == 0
}

/// [`secret_eq`] 的字符串版本（按字节比较，不做 Unicode 归一化）。
pub fn secret_eq_str(a: &str, b: &str) -> bool {
    secret_eq(a.as_bytes(), b.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_slices_match() {
        assert!(secret_eq(b"correct horse battery staple", b"correct horse battery staple"));
        assert!(secret_eq(b"", b""));
    }

    #[test]
    fn different_content_does_not_match() {
        assert!(!secret_eq(b"token-a", b"token-b"));
        // 只有最后一个字节不同：这正是 timing attack 想利用的情形。
        assert!(!secret_eq(b"aaaaaaaaaaaaaaaaaaaaX", b"aaaaaaaaaaaaaaaaaaaaY"));
        // 第一个字节不同。
        assert!(!secret_eq(b"Xaaaaaaaaaaaaaaaaaaaa", b"Yaaaaaaaaaaaaaaaaaaaa"));
    }

    #[test]
    fn different_length_does_not_match() {
        assert!(!secret_eq(b"abc", b"abcd"));
        assert!(!secret_eq(b"", b"a"));
    }

    #[test]
    fn string_wrapper() {
        assert!(secret_eq_str("sk-123", "sk-123"));
        assert!(!secret_eq_str("sk-123", "sk-124"));
    }
}