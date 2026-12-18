//! MyBatis 日志 → 可执行 SQL 的纯文本还原。
//!
//! 这里全部是不碰 host 的纯逻辑：解析 `Preparing:` / `Parameters:` 日志、
//! 按 `?` 顺序回填参数、按 Java 类型决定加不加引号，以及展示用的换行美化。
//! 放在独立模块是为了能直接用 `cargo test` 覆盖各种真实日志格式。

use serde::{Deserialize, Serialize};

mod format;
mod params;
mod parse;
mod text;
#[cfg(test)]
mod tests;

use format::*;
use params::*;
use parse::*;
pub(crate) use text::strip_ansi;

/// 单次输入的上限，避免把整份控制台输出推给沙箱面板。
pub const MAX_INPUT_BYTES: usize = 512 * 1024;
/// 单次最多还原多少条 SQL。
pub const MAX_ENTRIES: usize = 300;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Options {
    /// `single` / `double`：字符串与日期参数使用的引号。
    pub quote: String,
    /// `NULL` / `null`：空值的写法。
    pub null_literal: String,
    /// 展示时把 SQL 关键字转成大写（只影响展示，不影响复制的单行 SQL）。
    pub uppercase_keywords: bool,
    /// 展示时按子句换行。
    pub pretty: bool,
    /// 还原结果末尾补分号。
    pub semicolon: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            quote: "single".to_string(),
            null_literal: "NULL".to_string(),
            uppercase_keywords: false,
            pretty: true,
            semicolon: false,
        }
    }
}

impl Options {
    pub fn normalize(mut self) -> Self {
        if self.quote != "double" {
            self.quote = "single".to_string();
        }
        if self.null_literal != "null" {
            self.null_literal = "NULL".to_string();
        }
        self
    }

    fn quote_char(&self) -> char {
        if self.quote == "double" { '"' } else { '\'' }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Restored {
    /// 可直接执行、单行的 SQL。
    pub sql: String,
    /// 按当前展示选项美化后的版本。
    pub pretty: String,
    /// 原始 Preparing 行（去掉日志前缀），方便对照。
    pub original: String,
    /// 回填后每个参数长什么样。
    pub params: Vec<String>,
    /// 参数在日志里的 Java 类型名。
    pub types: Vec<String>,
    pub warnings: Vec<String>,
    /// SQL 类型（SELECT / INSERT / UPDATE / DELETE …），供筛选与徽章使用。
    pub kind: String,
    /// 日志前缀里的 logger / mapper 名，供分组着色使用。
    pub logger: String,
    /// 日志里解析出的耗时（毫秒）。
    pub elapsed_ms: Option<u64>,
    /// `<== Total:` / `Updates:` 之类的结果行数。
    pub rows: Option<u64>,
    /// 参数对照表：序号、原始值、Java 类型、回填结果。
    pub param_rows: Vec<ParamRow>,
    /// 静态风险提示（无 WHERE 的 UPDATE/DELETE 等）。
    pub risks: Vec<String>,
    /// 识别到的日志方言。
    pub dialect: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ParamRow {
    pub index: usize,
    pub raw: String,
    pub java_type: String,
    pub rendered: String,
}

#[derive(Default, Clone, Debug)]
struct Entry {
    sql: String,
    /// MyBatis 风格的 `1(Long), 2(String)` 参数文本。
    params: Option<String>,
    /// 已经解析好的参数（EclipseLink / 分片日志等无类型标注的格式用）。
    parsed_params: Option<Vec<Param>>,
    /// 单条记录的方言（不同来源混在一起时以它为准）。
    dialect: Option<String>,
    /// 从日志前缀里提取的 logger / mapper 名。
    logger: String,
    elapsed_ms: Option<u64>,
    rows: Option<u64>,
}

#[derive(Clone, Debug)]
struct Param {
    value: String,
    ty: Option<String>,
}

/// 入口：还原整段日志。第二个返回值是全局提示（截断、没识别到日志等）。
pub fn restore(log: &str, opt: &Options) -> (Vec<Restored>, Vec<String>) {
    let mut notes = Vec::new();
    let truncated = log.len() > MAX_INPUT_BYTES;
    let safe = truncate_utf8(log, MAX_INPUT_BYTES);

    let mut entries = parse_entries(safe);
    if entries.is_empty() && looks_like_sql(safe) {
        entries.push(new_entry(safe.trim().to_string(), ""));
        notes.push("没有 Preparing 前缀，已按单条 SQL 原样格式化".to_string());
    }
    if entries.len() >= MAX_ENTRIES {
        notes.push(format!("最多只处理前 {MAX_ENTRIES} 条 SQL"));
    }
    if truncated {
        notes.push("输入超过 512 KiB，已截断到前半部分".to_string());
    }
    if entries.is_empty() {
        notes.push(
            "没有识别到 Preparing: 日志行；请粘贴含 Preparing / Parameters 的 MyBatis 日志"
                .to_string(),
        );
        return (Vec::new(), notes);
    }

    let dialect = detect_dialect(safe);

    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let params = match &entry.parsed_params {
            Some(v) => v.clone(),
            None => parse_params(entry.params.as_deref().unwrap_or("")),
        };
        let rendered: Vec<String> = params.iter().map(|p| render_param(p, opt)).collect();
        let (mut sql, placeholders) = replace_placeholders(&entry.sql, &rendered);
        let mut warnings: Vec<String> = Vec::new();
        if entry.params.is_none() && entry.parsed_params.is_none() && placeholders > 0 {
            warnings.push("日志里缺 Parameters 行，? 保持原样".to_string());
        }
        if placeholders > rendered.len() {
            warnings.push(format!(
                "占位符比参数多 {} 个，未匹配到的 ? 已保留",
                placeholders - rendered.len()
            ));
        }
        if rendered.len() > placeholders {
            warnings.push(format!(
                "参数比占位符多 {} 个，末尾参数已忽略",
                rendered.len() - placeholders
            ));
        }
        if opt.semicolon && !sql.trim_end().ends_with(';') {
            sql.push(';');
        }
        let pretty = display_sql(&sql, opt);
        let kind = sql_kind(&sql);
        let risks = detect_risks(&sql);
        let param_rows = params
            .iter()
            .zip(rendered.iter())
            .enumerate()
            .map(|(i, (p, r))| ParamRow {
                index: i + 1,
                raw: p.value.clone(),
                java_type: p.ty.clone().unwrap_or_default(),
                rendered: r.clone(),
            })
            .collect();
        out.push(Restored {
            sql,
            pretty,
            original: entry.sql,
            params: rendered,
            types: params
                .iter()
                .map(|p| p.ty.clone().unwrap_or_default())
                .collect(),
            warnings,
            kind,
            logger: entry.logger,
            elapsed_ms: entry.elapsed_ms,
            rows: entry.rows,
            param_rows,
            risks,
            dialect: entry.dialect.clone().unwrap_or_else(|| dialect.clone()),
        });
    }
    (out, notes)
}

pub fn truncate_utf8(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}
