//! SQL 类型 / 静态风险判断与展示格式化（关键字大写、子句换行）。

use super::Options;

pub(super) fn sql_kind(sql: &str) -> String {
    let first = sql
        .trim_start()
        .split(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    if [
        "SELECT", "INSERT", "UPDATE", "DELETE", "WITH", "REPLACE", "SHOW", "EXPLAIN", "TRUNCATE",
        "ALTER", "DROP", "MERGE",
    ]
    .contains(&first.as_str())
    {
        first
    } else {
        "SQL".to_string()
    }
}

/// 纯文本级的静态风险提示，不做 SQL 解析。
pub(super) fn detect_risks(sql: &str) -> Vec<String> {
    let low = sql.to_ascii_lowercase();
    let kind = sql_kind(sql);
    let has_where = low
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .any(|w| w == "where");
    let mut out = Vec::new();
    if matches!(kind.as_str(), "UPDATE" | "DELETE") && !has_where {
        out.push("UPDATE / DELETE 没有 WHERE 条件，会作用于全表".to_string());
    }
    if [
        "truncate table",
        "drop table",
        "drop database",
        "alter table",
    ]
    .iter()
    .any(|p| low.contains(p))
    {
        out.push("包含 TRUNCATE / DROP / ALTER，执行前请确认".to_string());
    }
    if kind == "SELECT" && low.contains("select *") && !has_where {
        out.push("SELECT 无过滤条件，可能返回全表数据".to_string());
    }
    out
}

pub(super) fn looks_like_sql(text: &str) -> bool {
    let t = text.trim_start().to_ascii_lowercase();
    [
        "select ", "select\n", "select(", "insert ", "update ", "delete ", "with ", "merge ",
        "replace ", "explain ", "call ",
    ]
    .iter()
    .any(|p| t.starts_with(p))
}

pub(super) const KEYWORDS: &[&str] = &[
    "select", "from", "where", "and", "or", "not", "null", "is", "in", "like", "between", "order",
    "by", "group", "having", "limit", "offset", "insert", "into", "values", "update", "set",
    "delete", "join", "left", "right", "inner", "cross", "on", "union", "all", "distinct", "as",
    "case", "when", "then", "else", "end", "asc", "desc", "count", "sum", "avg", "min", "max",
    "exists",
];

pub(super) const BREAK_BEFORE: &[&str] = &[
    "select",
    "from",
    "where",
    "and",
    "or",
    "order by",
    "group by",
    "having",
    "limit",
    "offset",
    "insert into",
    "values",
    "update",
    "set",
    "delete from",
    "left join",
    "right join",
    "inner join",
    "cross join",
    "join",
    "union all",
    "union",
];

pub(super) const PAIR_BREAKS: &[&str] = &[
    "order by",
    "group by",
    "insert into",
    "delete from",
    "left join",
    "right join",
    "inner join",
    "cross join",
    "union all",
];

pub(super) const INDENTED: &[&str] = &["and", "or", "values", "set", "limit", "offset", "having"];

pub(super) fn is_word_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$'
}

/// 收集引号与注释之外的单词（字节范围 + 小写内容）。
pub(super) fn words_outside_quotes(sql: &str) -> Vec<(usize, usize, String)> {
    let bytes = sql.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut quote: Option<u8> = None;
    let mut line_comment = false;
    let mut block_comment = false;
    while i < bytes.len() {
        let c = bytes[i];
        if line_comment {
            if c == b'\n' {
                line_comment = false;
            }
            i += 1;
            continue;
        }
        if block_comment {
            if c == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                block_comment = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if let Some(q) = quote {
            if c == q {
                if i + 1 < bytes.len() && bytes[i + 1] == q {
                    i += 2;
                    continue;
                }
                quote = None;
            } else if c == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        match c {
            b'\'' | b'"' | b'`' => {
                quote = Some(c);
                i += 1;
            }
            b'-' if i + 1 < bytes.len() && bytes[i + 1] == b'-' => {
                line_comment = true;
                i += 2;
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => {
                block_comment = true;
                i += 2;
            }
            _ if is_word_byte(c) => {
                let start = i;
                while i < bytes.len() && is_word_byte(bytes[i]) {
                    i += 1;
                }
                let word = String::from_utf8_lossy(&bytes[start..i]).to_ascii_lowercase();
                out.push((start, i, word));
            }
            _ => i += 1,
        }
    }
    out
}

pub(super) fn uppercase_keywords(sql: &str) -> String {
    let words = words_outside_quotes(sql);
    let mut out = String::with_capacity(sql.len());
    let mut cursor = 0usize;
    for (s, e, w) in &words {
        if KEYWORDS.contains(&w.as_str()) {
            out.push_str(&sql[cursor..*s]);
            out.push_str(&w.to_ascii_uppercase());
            cursor = *e;
        }
    }
    out.push_str(&sql[cursor..]);
    out
}

pub(super) fn insert_breaks(sql: &str) -> String {
    let words = words_outside_quotes(sql);
    let mut points: Vec<(usize, &'static str)> = Vec::new();
    let mut i = 0usize;
    while i < words.len() {
        let (s, _, w) = &words[i];
        let mut phrase = w.clone();
        let mut consumed = 1usize;
        if let Some((_, _, next)) = words.get(i + 1) {
            let pair = format!("{w} {next}");
            if PAIR_BREAKS.contains(&pair.as_str()) {
                phrase = pair;
                consumed = 2;
            }
        }
        if BREAK_BEFORE.contains(&phrase.as_str()) {
            if *s > 0 {
                let indent = if INDENTED.contains(&phrase.as_str()) {
                    "  "
                } else {
                    ""
                };
                points.push((*s, indent));
            }
            i += consumed;
            continue;
        }
        i += 1;
    }
    let mut out = sql.to_string();
    for (pos, indent) in points.iter().rev() {
        if *pos < out.len() && out.as_bytes().get(pos.saturating_sub(1)) != Some(&b'\n') {
            out.insert_str(*pos, &format!("\n{indent}"));
        }
    }
    // 换行后上一行末尾会残留空格，清掉；字符串字面量里的换行尾空格极少见。
    out.lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
}

/// 展示用版本：关键字大写 + 子句换行 + 可选分号。不影响复制出去的单行 SQL。
pub fn display_sql(sql: &str, opt: &Options) -> String {
    let mut s = if opt.uppercase_keywords {
        uppercase_keywords(sql)
    } else {
        sql.to_string()
    };
    if opt.pretty {
        s = insert_breaks(&s);
    }
    if opt.semicolon && !s.trim_end().ends_with(';') {
        s.push(';');
    }
    s
}
