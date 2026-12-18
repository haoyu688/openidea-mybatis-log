//! 行文本清理与小工具：ANSI 转义、log4j2 JSON、logger / 耗时 / 行数提取。

pub(super) fn find_marker(line: &str, marker: &str) -> Option<usize> {
    line.to_ascii_lowercase().find(&marker.to_ascii_lowercase())
}

/// 去掉终端 ANSI 颜色/样式转义序列（`\x1b[32m` 之类）。
pub(crate) fn strip_ansi(s: &str) -> String {
    if !s.contains('\u{1b}') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        match chars.peek().copied() {
            Some('[') => {
                chars.next();
                // CSI：参数/中间字节，直到 @ ~ 之间的终止字节
                for n in chars.by_ref() {
                    if ('@'..='~').contains(&n) {
                        break;
                    }
                }
            }
            Some(']') => {
                chars.next();
                // OSC：直到 BEL 或 ESC \
                for n in chars.by_ref() {
                    if n == '\u{7}' {
                        break;
                    }
                    if n == '\u{1b}' {
                        if chars.peek() == Some(&'\\') {
                            chars.next();
                        }
                        break;
                    }
                }
            }
            Some(_) => {
                chars.next();
            }
            None => {}
        }
    }
    out
}

/// 单行清理：去 ANSI 转义；log4j2 等 JSON 布局取 `message` 字段。
pub(super) fn clean_line(raw: &str) -> String {
    let t = strip_ansi(raw.trim());
    if t.starts_with('{')
        && t.contains("\"message\"")
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&t)
        && let Some(msg) = v.get("message").and_then(|m| m.as_str())
    {
        return strip_ansi(msg);
    }
    t
}

/// 把 p6spy 旧式 `|statement|` / `|parameters|` 规整成 Preparing / Parameters 文本。
pub(super) fn normalize_line(raw: &str) -> String {
    let t = clean_line(raw);
    let low = t.to_ascii_lowercase();
    // 只认行首就是 `|statement|` / `|parameters|` 的旧式写法；p6spy 默认单行
    // `时间|耗时|statement|...` 后面还有别的分段，交给完整 SQL 解析器。
    if low.starts_with("|statement|") {
        return format!("Preparing: {}", t["|statement|".len()..].trim());
    }
    if low.starts_with("|parameters|") {
        return format!("Parameters: {}", t["|parameters|".len()..].trim());
    }
    t
}

/// 去掉一层首尾方括号；值里本身带 `]` 也不会被截断。
pub(super) fn unwrap_brackets(s: &str) -> String {
    let t = s.trim();
    if t.starts_with('[') && t.ends_with(']') && t.len() >= 2 {
        t[1..t.len() - 1].trim().to_string()
    } else {
        t.to_string()
    }
}

/// 从 Preparing 行的前缀里挑一个短 logger / mapper 名。
pub(super) fn extract_logger(prefix: &str) -> String {
    let cleaned = prefix
        .replace("==>", " ")
        .replace("<==", " ")
        .replace("-->", " ");
    let mut best = "";
    for tok in cleaned.split_whitespace() {
        let t = tok.trim_end_matches(':');
        if t.contains('.')
            && !t.contains(':')
            && t.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        {
            best = t;
        }
    }
    if best.is_empty() {
        return String::new();
    }
    let parts: Vec<&str> = best.split('.').collect();
    let short = if parts.len() > 2 {
        parts[parts.len() - 2..].join(".")
    } else {
        best.to_string()
    };
    short.chars().take(48).collect()
}

/// 从 `(123 ms)` / `Time: 12 ms` / `耗时 12 毫秒` 里取毫秒数。
pub(super) fn parse_duration_ms(s: &str) -> Option<u64> {
    let low = s.to_ascii_lowercase();
    let marker = low.find("ms").or_else(|| low.find("毫秒"))?;
    let before = s[..marker].trim_end();
    let digits: String = before
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    digits
        .trim_end_matches('.')
        .parse::<f64>()
        .ok()
        .map(|n| n.round() as u64)
}

/// 从 `<== Total: 1` / `Updates: 2` 里取影响或返回行数。
pub(super) fn parse_rows(s: &str) -> Option<u64> {
    let low = s.to_ascii_lowercase();
    for key in ["total:", "updates:", "rows:", "影响行数:", "affected rows:"] {
        if let Some(i) = low.find(key) {
            let rest = s[i + key.len()..].trim();
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            if !digits.is_empty() {
                return digits.parse().ok();
            }
        }
    }
    None
}
