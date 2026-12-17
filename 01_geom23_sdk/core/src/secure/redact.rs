// USD 符合性待核：未过契约 §21 三闸
//! 是什么：脱敏：通用掩码、URL 查询参数里的令牌、敏感请求头。
//! 参数和返回：mask(&str) -> Masked；mask_url；mask_header(name, value)；is_sensitive_key(name) -> bool。
//! 一般用法：任何要写日志或展示的字符串先过一遍，掩码固定 8 星号，不泄露原长度。
//! 用在案例：暂无

/// 固定掩码：永远是 8 个星号，不含长度信息。
pub const MASK: &str = "********";

/// 必须脱敏的**参数名 / 配置项名**（小写比较）。
///
/// 这是一份白名单式的表：新增服务时补一行。宁可扩大匹配面，
/// 也不要按「值看起来像不像密钥」来猜——那必然误报与漏报。
const SENSITIVE_KEYS: &[&str] = &[
    "key",
    "api_key",
    "apikey",
    "api-key",
    "access_key",
    "accesskey",
    "token",
    "access_token",
    "refresh_token",
    "auth",
    "authorization",
    "secret",
    "client_secret",
    "password",
    "passwd",
    "pwd",
    "sig",
    "signature",
    "credential",
    "credentials",
];

/// 必须脱敏的**请求头**（小写比较）。
const SENSITIVE_HEADERS: &[&str] = &[
    "authorization",
    "proxy-authorization",
    "cookie",
    "set-cookie",
    "x-api-key",
    "x-auth-token",
];

/// 通用掩码：无论原文多长，一律返回 [`MASK`]。
///
/// 不保留首尾的原因见模块文档：保留会泄露长度、短 key 等于没遮、
/// 固定前缀（`sk-`）也等于白送。
pub fn mask(_secret: &str) -> &'static str {
    MASK
}

/// 配置项名 / 参数名是否敏感。
pub fn is_sensitive_key(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if SENSITIVE_KEYS.contains(&lower.as_str()) {
        return true;
    }
    // 兼容 `x-api-key`、`my_service_token` 这类带前缀/后缀的写法：
    // 只要名字里出现敏感词（按 `_`、`-` 切分后整段匹配）就算敏感。
    lower
        .split(['_', '-', '.'])
        .any(|part| SENSITIVE_KEYS.contains(&part))
}

/// 请求头是否敏感。
pub fn is_sensitive_header(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    SENSITIVE_HEADERS.contains(&lower.as_str())
}

/// 掩码 URL 中 query 的敏感参数，保留参数名与其余部分。
///
/// `https://api.example.com/v1?key=sk-xxx&model=gpt`
/// → `https://api.example.com/v1?key=********&model=gpt`
///
/// 只处理 `?` 之后的 query 与 `#` 之前的片段；path 里的内容不动
/// （path 里放密钥是服务设计问题，掩码无法猜出哪一段是密钥）。
pub fn mask_url(url: &str) -> String {
    let (before_fragment, fragment) = match url.split_once('#') {
        Some((head, frag)) => (head, Some(frag)),
        None => (url, None),
    };

    let (base, query) = match before_fragment.split_once('?') {
        Some((base, q)) => (base, Some(q)),
        None => (before_fragment, None),
    };

    let mut out = String::with_capacity(url.len());
    out.push_str(base);

    if let Some(query) = query {
        out.push('?');
        for (i, pair) in query.split('&').enumerate() {
            if i > 0 {
                out.push('&');
            }
            match pair.split_once('=') {
                Some((name, _value)) if is_sensitive_key(name) => {
                    out.push_str(name);
                    out.push('=');
                    out.push_str(MASK);
                }
                _ => out.push_str(pair),
            }
        }
    }

    if let Some(frag) = fragment {
        out.push('#');
        out.push_str(frag);
    }
    out
}

/// 掩码请求头的值。`Authorization: Bearer xxx` 保留 scheme 只遮凭据。
pub fn mask_header(name: &str, value: &str) -> String {
    if !is_sensitive_header(name) {
        return value.to_string();
    }

    let lower = name.trim().to_ascii_lowercase();
    // Bearer / Basic / Digest 这类 scheme 要保留：排查时要知道用的是哪种认证。
    if matches!(lower.as_str(), "authorization" | "proxy-authorization")
        && let Some((scheme, _)) = value.split_once(' ')
        && scheme.len() <= 16
        && scheme.chars().all(|c| c.is_ascii_alphabetic())
    {
        return format!("{scheme} {MASK}");
    }
    MASK.to_string()
}

/// 生成「同一个密钥的指纹」，用于日志里区分两个 key 是不是同一个。
///
/// 实现用 FNV-1a 32 位，输出 8 位十六进制。
///
/// **这与计划里的「SHA-256 前 8 位」不同**：项目明确不自研密码学，
/// 而 SHA-256 需要自己写 60 轮压缩函数。FNV 不是密码学哈希，
/// 只保证「同一输入同一输出、不同输入大概率不同」，**不抗碰撞攻击**——
/// 用作调试指纹足够，不要用它做任何安全判断。
pub fn mask_id(secret: &str) -> String {
    let mut h: u32 = 0x811c_9dc5;
    for b in secret.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    format!("{h:08x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_is_always_eight_stars() {
        assert_eq!(mask(""), MASK);
        assert_eq!(mask("a"), MASK);
        assert_eq!(mask("sk-1234567890abcdef"), MASK);
        assert_eq!(MASK.len(), 8);
    }

    #[test]
    fn sensitive_keys() {
        assert!(is_sensitive_key("key"));
        assert!(is_sensitive_key("API_KEY"));
        assert!(is_sensitive_key("access_token"));
        assert!(is_sensitive_key("x-api-key"));
        assert!(is_sensitive_key("client_secret"));
        assert!(is_sensitive_key("password"));

        assert!(!is_sensitive_key("model"));
        assert!(!is_sensitive_key("keynote"));
        assert!(!is_sensitive_key("tokenizer"));
    }

    #[test]
    fn url_query_is_masked() {
        let url = "https://api.example.com/v1/chat?key=sk-abc123&model=gpt-4&token=xyz";
        let masked = mask_url(url);
        assert_eq!(
            masked,
            "https://api.example.com/v1/chat?key=********&model=gpt-4&token=********"
        );
        // 不含原密钥。
        assert!(!masked.contains("sk-abc123"));
        assert!(!masked.contains("xyz"));
    }

    #[test]
    fn url_without_query_or_with_fragment() {
        assert_eq!(
            mask_url("https://example.com/a/b?x=1"),
            "https://example.com/a/b?x=1"
        );
        assert_eq!(mask_url("https://example.com/path"), "https://example.com/path");
        assert_eq!(
            mask_url("https://e.com/p?api_key=k#frag"),
            "https://e.com/p?api_key=********#frag"
        );
        // 空值的敏感参数也照样遮。
        assert_eq!(mask_url("https://e.com?secret="), "https://e.com?secret=********");
    }

    #[test]
    fn header_masking_keeps_scheme() {
        assert_eq!(
            mask_header("Authorization", "Bearer sk-123456"),
            "Bearer ********"
        );
        assert_eq!(mask_header("authorization", "Basic dXNlcjpwYXNz"), "Basic ********");
        assert_eq!(mask_header("Cookie", "session=abc"), MASK);
        assert_eq!(mask_header("X-Api-Key", "abc"), MASK);
        // 非敏感头原样返回。
        assert_eq!(mask_header("Content-Type", "application/json"), "application/json");
        // scheme 不规范时整段遮。
        assert_eq!(mask_header("Authorization", "no-space-value"), MASK);
    }

    #[test]
    fn fingerprint_is_stable_and_short() {
        let a = mask_id("sk-123");
        assert_eq!(a.len(), 8);
        assert_eq!(a, mask_id("sk-123"));
        assert_ne!(a, mask_id("sk-124"));
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        // 指纹不是原文。
        assert!(!a.contains("sk"));
    }
}