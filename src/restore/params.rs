//! 参数解析、类型判断、回填与 `?` 占位符替换。

use super::{Options, Param};

/// 把 `1(Long), 张三(String), null` 拆成参数。
///
/// MyBatis 打印值时不会转义逗号，所以字符串值里的逗号会被 `split(',')` 误切；
/// 修复办法是：没有类型后缀、也不像合法裸值的片段，并入后一段再判一次。
pub(super) fn parse_params(raw: &str) -> Vec<Param> {
    let mut raw = raw.trim();
    // 有些框架把参数列表包成 [a, b]；`[]` 表示一个参数都没有。
    if raw.starts_with('[') && raw.ends_with(']') {
        raw = raw[1..raw.len() - 1].trim();
    }
    if raw.is_empty() {
        return Vec::new();
    }
    let mut parts: Vec<String> = raw.split(',').map(str::to_string).collect();
    let mut i = 0;
    while i + 1 < parts.len() {
        let (value, ty) = split_type_suffix(&parts[i]);
        if ty.is_none() && !value.is_empty() && !is_bare_value(&value) {
            let next = parts.remove(i + 1);
            parts[i].push(',');
            parts[i].push_str(&next);
            continue; // 合并后再检查一次，别急着往后走
        }
        i += 1;
    }
    parts
        .iter()
        .map(|s| {
            let (value, ty) = split_type_suffix(s);
            Param { value, ty }
        })
        .collect()
}

/// 拆出末尾的 `(JavaType)`。类型名只允许字母数字与 `_ . [ ] $`。
pub(super) fn split_type_suffix(token: &str) -> (String, Option<String>) {
    let t = token.trim();
    if !t.ends_with(')') {
        return (t.to_string(), None);
    }
    let Some(open) = t.rfind('(') else {
        return (t.to_string(), None);
    };
    let inner = &t[open + 1..t.len() - 1];
    let valid = !inner.is_empty()
        && inner
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '[' | ']' | '$'));
    if !valid {
        return (t.to_string(), None);
    }
    (t[..open].trim_end().to_string(), Some(inner.to_string()))
}

pub(super) fn is_bare_value(v: &str) -> bool {
    let v = v.trim();
    if v.is_empty() {
        return true;
    }
    if matches!(
        v.to_ascii_lowercase().as_str(),
        "null" | "nil" | "none" | "true" | "false"
    ) {
        return true;
    }
    v.parse::<f64>().is_ok()
}

pub(super) const NUMERIC_TYPES: &[&str] = &[
    "byte",
    "short",
    "int",
    "integer",
    "long",
    "float",
    "double",
    "bigdecimal",
    "biginteger",
    "number",
    "numeric",
    "decimal",
    "smallint",
    "tinyint",
    "real",
    "double precision",
    "int2",
    "int4",
    "int8",
    "serial",
    "bigserial",
    "atomicinteger",
    "atomiclong",
    "bigint",
];

/// 只取类型名的简短形式：`java.lang.String` → `string`。
fn short_type(ty: &str) -> String {
    ty.rsplit('.').next().unwrap_or(ty).to_ascii_lowercase()
}

/// 明确是字符串的类型：即使内容长得像数字也必须加引号。
pub(super) fn is_string_type(ty: &str) -> bool {
    matches!(
        short_type(ty).as_str(),
        "string"
            | "char"
            | "character"
            | "varchar"
            | "nvarchar"
            | "nchar"
            | "text"
            | "clob"
    )
}

pub(super) fn is_temporal_type(ty: &str) -> bool {
    matches!(
        short_type(ty).as_str(),
        "timestamp"
            | "date"
            | "time"
            | "datetime"
            | "localdate"
            | "localtime"
            | "localdatetime"
            | "offsetdatetime"
            | "zoneddatetime"
            | "instant"
    )
}

pub(super) fn is_numeric(ty: Option<&str>, value: &str) -> bool {
    if let Some(t) = ty {
        let short = short_type(t);
        if NUMERIC_TYPES.contains(&short.as_str()) {
            return true;
        }
        // 明确是字符串 / 时间 / 布尔的类型，即使内容是 `123` 也必须加引号
        if is_string_type(t)
            || is_temporal_type(t)
            || matches!(short.as_str(), "boolean" | "bool")
        {
            return false;
        }
    }
    value.parse::<f64>().is_ok()
}

pub(super) fn render_param(p: &Param, opt: &Options) -> String {
    let mut v = p.value.trim().to_string();
    // 日志里偶尔会把字符串值再包一层引号，去掉避免生成 '"abc"'。
    if v.len() >= 2 {
        let bytes = v.as_bytes();
        let first = bytes[0];
        let last = bytes[bytes.len() - 1];
        if (first == b'\'' && last == b'\'') || (first == b'"' && last == b'"') {
            v = v[1..v.len() - 1].to_string();
        }
    }
    let low = v.to_ascii_lowercase();
    if matches!(low.as_str(), "null" | "nil" | "none") {
        // `null` 才是 NULL；`null(String)` 是字符串内容为 "null"，要加引号。
        let string_typed = p.ty.as_deref().is_some_and(is_string_type);
        if !string_typed {
            return opt.null_literal.clone();
        }
    }
    if v.is_empty() {
        return if p.ty.is_some() {
            let q = opt.quote_char();
            format!("{q}{q}")
        } else {
            opt.null_literal.clone()
        };
    }
    if p.ty.as_deref().is_some_and(is_temporal_type)
        && v.ends_with(".0")
        && v.len() > 2
        && (v.contains(':') || v.contains('-'))
    {
        // Java Timestamp 的 `.0` 毫秒占位在部分方言里会报错，展示时去掉
        v.truncate(v.len() - 2);
    }
    if is_numeric(p.ty.as_deref(), &v) || matches!(low.as_str(), "true" | "false") {
        return v;
    }
    let q = opt.quote_char();
    let escaped = if q == '\'' {
        v.replace('\'', "''")
    } else {
        v.replace('"', "\"\"")
    };
    format!("{q}{escaped}{q}")
}

/// 按 `?` 顺序回填；跳过字符串字面量与注释里的问号。
/// 返回 (回填后的 SQL, 遇到的占位符总数)。
pub(super) fn replace_placeholders(sql: &str, params: &[String]) -> (String, usize) {
    let mut out = String::with_capacity(sql.len() + params.len() * 8);
    let mut chars = sql.chars().peekable();
    let mut quote: Option<char> = None;
    let mut line_comment = false;
    let mut block_comment = false;
    let mut used = 0usize;
    let mut placeholders = 0usize;

    while let Some(c) = chars.next() {
        if line_comment {
            out.push(c);
            if c == '\n' {
                line_comment = false;
            }
            continue;
        }
        if block_comment {
            out.push(c);
            if c == '*' && chars.peek() == Some(&'/') {
                out.push(chars.next().unwrap());
                block_comment = false;
            }
            continue;
        }
        if let Some(q) = quote {
            out.push(c);
            if c == q {
                if chars.peek() == Some(&q) {
                    out.push(chars.next().unwrap()); // '' 转义
                } else {
                    quote = None;
                }
            } else if c == '\\' && q == '\'' && chars.peek().is_some() {
                out.push(chars.next().unwrap());
            }
            continue;
        }
        match c {
            '\'' | '"' | '`' => {
                quote = Some(c);
                out.push(c);
            }
            '-' if chars.peek() == Some(&'-') => {
                out.push(c);
                out.push(chars.next().unwrap());
                line_comment = true;
            }
            '/' if chars.peek() == Some(&'*') => {
                out.push(c);
                out.push(chars.next().unwrap());
                block_comment = true;
            }
            '?' => {
                placeholders += 1;
                if let Some(p) = params.get(used) {
                    out.push_str(p);
                    used += 1;
                } else {
                    out.push('?');
                }
            }
            _ => out.push(c),
        }
    }
    (out, placeholders)
}
