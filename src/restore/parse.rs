//! 各框架日志的解析：MyBatis / Hibernate / ShardingSphere / p6spy /
//! log4jdbc / jOOQ / EclipseLink / Spring JdbcTemplate。

use super::format::looks_like_sql;
use super::text::*;
use super::{Entry, Param, MAX_ENTRIES};

pub(super) fn new_entry(sql: String, prefix: &str) -> Entry {
    Entry {
        sql,
        params: None,
        parsed_params: None,
        dialect: None,
        logger: extract_logger(prefix),
        elapsed_ms: parse_duration_ms(prefix),
        rows: None,
    }
}

// ---------------------------------------------------------------- Hibernate

/// Hibernate 的 SQL 行：`Hibernate: select ...`（show_sql）或
/// `... org.hibernate.SQL : select ...` / `... o.h.SQL : select ...`（logger）。
/// 返回 (前缀, SQL 文本)。
pub(super) fn hibernate_sql_parts(line: &str) -> Option<(String, String)> {
    let low = line.to_ascii_lowercase();
    if let Some(pos) = low.find("hibernate:") {
        let prev_ok = pos == 0 || {
            let b = low.as_bytes()[pos - 1];
            !(b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
        };
        if prev_ok {
            let sql = line[pos + "hibernate:".len()..].trim_start().to_string();
            return Some((line[..pos].to_string(), sql));
        }
    }
    for token in ["org.hibernate.sql", "o.h.sql", "hibernate.sql"] {
        let mut from = 0usize;
        while let Some(rel) = low[from..].find(token) {
            let idx = from + rel;
            let end = idx + token.len();
            let prev_ok = idx == 0 || {
                let b = low.as_bytes()[idx - 1];
                !(b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
            };
            let next_ok = match low.as_bytes().get(end) {
                None => true,
                Some(&b) => !(b.is_ascii_alphanumeric() || b == b'_' || b == b'.'),
            };
            if prev_ok && next_ok {
                let rest = line[end..].trim_start();
                if let Some(after) = rest.strip_prefix(':').or_else(|| rest.strip_prefix('-')) {
                    return Some((line[..idx].to_string(), after.trim_start().to_string()));
                }
            }
            from = end;
        }
    }
    None
}

pub(super) fn is_hibernate_log(log: &str) -> bool {
    for raw in log.lines() {
        let line = clean_line(raw);
        if line.is_empty() {
            continue;
        }
        let low = line.to_ascii_lowercase();
        if low.contains("binding parameter") {
            return true;
        }
        if low.contains("binding '") && low.contains("to parameter:") {
            return true;
        }
        if hibernate_sql_parts(&line).is_some() {
            return true;
        }
    }
    false
}

pub(super) fn hibernate_token(value: String, ty: &str) -> String {
    if value.eq_ignore_ascii_case("null") {
        return "null".to_string();
    }
    if ty.is_empty() {
        if value.is_empty() {
            return "null".to_string();
        }
        return value;
    }
    format!("{value}({ty})")
}

/// 解析一条 `binding parameter ...`（三种版本）：
/// - Hibernate 6.3+：`binding parameter (1:BIGINT) <- [7]`
/// - Hibernate 5/6：`binding parameter [1] as [VARCHAR] - [ACTIVE]`
/// - 无序号变体：`binding parameter as [VARCHAR] - [ACTIVE]`
pub(super) fn parse_hibernate_binding(line: &str, pos: usize) -> Option<(Option<usize>, String)> {
    let rest = line[pos + "binding parameter".len()..].trim();
    if rest.starts_with('(') {
        let close = rest.find(')')?;
        let spec = &rest[1..close];
        let (idx_s, ty) = spec.split_once(':')?;
        let idx = idx_s.trim().parse::<usize>().ok();
        let after = rest[close + 1..].trim_start();
        let value_part = after.strip_prefix("<-")?;
        let value = unwrap_brackets(value_part);
        return Some((idx, hibernate_token(value, ty.trim())));
    }
    let mut work = rest;
    let mut idx: Option<usize> = None;
    if work.starts_with('[')
        && let Some(close) = work.find(']')
    {
        idx = work[1..close].trim().parse::<usize>().ok();
        work = work[close + 1..].trim_start();
    }
    let mut ty = String::new();
    if work.to_ascii_lowercase().starts_with("as") {
        let after_as = work[2..].trim_start();
        if after_as.starts_with('[')
            && let Some(close) = after_as.find(']')
        {
            ty = after_as[1..close].trim().to_string();
            work = after_as[close + 1..].trim_start();
        } else if let Some((t, v)) = after_as.split_once(" - ") {
            ty = t.trim().to_string();
            work = v.trim_start();
        } else {
            ty = after_as.trim().to_string();
            work = "";
        }
    }
    let value_part = if let Some(after) = work.strip_prefix('-') {
        after.trim_start()
    } else {
        work
    };
    let value = unwrap_brackets(value_part);
    Some((idx, hibernate_token(value, &ty)))
}

/// Hibernate 3/4 旧格式：`binding '10.0' to parameter: 1`。
pub(super) fn parse_old_hibernate_binding(line: &str) -> Option<(Option<usize>, String)> {
    let low = line.to_ascii_lowercase();
    let pos = low.find("binding '")?;
    let after = &line[pos + "binding '".len()..];
    let end = after.find('\'')?;
    let value = after[..end].to_string();
    let rest = &after[end + 1..];
    let rest_low = rest.to_ascii_lowercase();
    let p = rest_low.find("to parameter:")?;
    let num: String = rest[p + "to parameter:".len()..]
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let idx = num.parse::<usize>().ok();
    Some((idx, hibernate_token(value, "")))
}

pub(super) fn flush_hibernate(
    entries: &mut Vec<Entry>,
    current: &mut Option<Entry>,
    bindings: &mut Vec<(Option<usize>, String)>,
) {
    if let Some(mut e) = current.take() {
        if !bindings.is_empty() && bindings.iter().all(|(i, _)| i.is_some()) {
            bindings.sort_by_key(|(i, _)| *i);
        }
        e.params = Some(
            bindings
                .iter()
                .map(|(_, t)| t.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        );
        bindings.clear();
        push_entry(entries, e);
    }
}

/// Hibernate 的 SQL 与参数是分开若干行打印的，单独走一条解析路径。
pub(super) fn parse_hibernate(log: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut current: Option<Entry> = None;
    let mut bindings: Vec<(Option<usize>, String)> = Vec::new();
    let mut collecting_sql = false;

    for raw in log.lines() {
        let line = clean_line(raw);
        if line.is_empty() {
            continue;
        }
        let low = line.to_ascii_lowercase();

        if let Some(pos) = low.find("binding parameter") {
            if let Some((idx, token)) = parse_hibernate_binding(&line, pos) {
                bindings.push((idx, token));
            }
            collecting_sql = false;
            continue;
        }
        if let Some((idx, token)) = parse_old_hibernate_binding(&line) {
            bindings.push((idx, token));
            collecting_sql = false;
            continue;
        }
        if let Some((prefix, sql)) = hibernate_sql_parts(&line) {
            flush_hibernate(&mut entries, &mut current, &mut bindings);
            current = Some(new_entry(sql.trim().to_string(), &prefix));
            collecting_sql = true;
            continue;
        }
        if collecting_sql {
            if let Some(e) = current.as_mut()
                && is_sql_continuation(raw, &line)
            {
                if !e.sql.is_empty() {
                    e.sql.push(' ');
                }
                e.sql.push_str(line.trim());
                continue;
            }
            collecting_sql = false;
        }
        if let Some(e) = current.as_mut() {
            if e.rows.is_none() {
                e.rows = parse_rows(&line);
            }
            if e.elapsed_ms.is_none() {
                e.elapsed_ms = parse_duration_ms(&line);
            }
        }
    }
    flush_hibernate(&mut entries, &mut current, &mut bindings);
    entries
}

/// `format_sql=true` 时 Hibernate 会把 SQL 拆成缩进的多行续行。
pub(super) fn is_sql_continuation(raw: &str, clean: &str) -> bool {
    if clean.is_empty() {
        return false;
    }
    if raw.starts_with(' ') || raw.starts_with('\t') {
        return true;
    }
    let low = clean.to_ascii_lowercase();
    if low.starts_with("at ") || low.starts_with("caused by") {
        return false;
    }
    const STARTS: &[&str] = &[
        "select", "from", "where", "and ", "and\n", "or ", "order", "group", "having", "limit",
        "offset", "join", "left", "right", "inner", "outer", "on ", "union", "set ", "values",
        "insert", "update", "delete", "merge", "with ", "case ", "when ", "then ", "else ", "end",
        "(", ")",
    ];
    STARTS.iter().any(|k| low.starts_with(k))
}

// ---------------------------------------------------------------- ShardingSphere

/// 拆分 `a, b, c`：尊重引号与括号层级，值里的逗号不会被切开。
pub(super) fn split_top_level_commas(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut depth = 0i32;
    for c in raw.chars() {
        if let Some(q) = quote {
            cur.push(c);
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '\'' | '"' => {
                quote = Some(c);
                cur.push(c);
            }
            '(' | '[' | '{' => {
                depth += 1;
                cur.push(c);
            }
            ')' | ']' | '}' => {
                depth -= 1;
                cur.push(c);
            }
            ',' if depth <= 0 => out.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

/// 没有类型标注的原始参数（EclipseLink `bind => [..]`、ShardingSphere `::: [..]`）：
/// 数字/布尔/null 原样，其余按字符串加引号；带引号的强制当字符串。
pub(super) fn untyped_param(tok: &str) -> Param {
    let t = tok.trim();
    if t.len() >= 2
        && ((t.starts_with('\'') && t.ends_with('\'')) || (t.starts_with('"') && t.ends_with('"')))
    {
        return Param {
            value: t[1..t.len() - 1].to_string(),
            ty: Some("String".to_string()),
        };
    }
    let low = t.to_ascii_lowercase();
    if matches!(low.as_str(), "null" | "nil" | "none" | "true" | "false")
        || t.parse::<f64>().is_ok()
    {
        return Param {
            value: t.to_string(),
            ty: None,
        };
    }
    Param {
        value: t.to_string(),
        ty: Some("String".to_string()),
    }
}

pub(super) fn parse_untyped_params(raw: &str) -> Vec<Param> {
    split_top_level_commas(raw)
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(untyped_param)
        .collect()
}

/// ShardingSphere：`Actual SQL: ds_0 ::: SELECT ... ? ::: [1, 'x']`。
/// `Logic SQL` 是改写前的逻辑语句，不单独收；`Actual SQL(simple)` 跳过。
pub(super) fn parse_sharding(log: &str) -> Vec<Entry> {
    let mut entries = Vec::new();
    for raw in log.lines() {
        let line = clean_line(raw);
        let low = line.to_ascii_lowercase();
        let Some(pos) = low.find("actual sql") else {
            continue;
        };
        let after_marker = line[pos + "actual sql".len()..].trim_start();
        if after_marker.starts_with('(') {
            continue;
        }
        let Some(rest) = after_marker.strip_prefix(':') else {
            continue;
        };
        let rest = rest.trim();
        let Some((_ds, sql_part)) = rest.split_once(":::") else {
            continue;
        };
        let mut sql = sql_part.trim().to_string();
        let mut params: Option<Vec<Param>> = None;
        if let Some(idx) = sql_part.rfind(":::") {
            let tail = sql_part[idx + 3..].trim();
            if tail.starts_with('[') && tail.ends_with(']') {
                let inner = tail[1..tail.len() - 1].trim();
                sql = sql_part[..idx].trim().to_string();
                params = Some(parse_untyped_params(inner));
            } else if tail.is_empty() {
                sql = sql_part[..idx].trim().to_string();
            }
        }
        if sql.is_empty() {
            continue;
        }
        let mut e = new_entry(sql, &line[..pos]);
        e.dialect = Some("sharding".to_string());
        e.parsed_params = params;
        push_entry(&mut entries, e);
    }
    entries
}

// ---------------------------------------------------------------- 已带实参的日志

pub(super) fn complete_entry(sql: String, elapsed: Option<u64>, dialect: &str) -> Entry {
    Entry {
        sql,
        // 已经是完整 SQL：没有 Parameters 也不算缺参数
        params: Some(String::new()),
        parsed_params: None,
        dialect: Some(dialect.to_string()),
        logger: String::new(),
        elapsed_ms: elapsed,
        rows: None,
    }
}

/// 相邻重复只合并「缺耗时 ↔ 有耗时」的两个版本（log4jdbc sqlonly/sqltiming 同一条）。
pub(super) fn push_complete(entries: &mut Vec<Entry>, e: Entry) {
    if entries.len() >= MAX_ENTRIES {
        return;
    }
    if let Some(last) = entries.last_mut()
        && last.sql == e.sql
        && (last.elapsed_ms.is_none() || e.elapsed_ms.is_none())
    {
        if last.elapsed_ms.is_none() {
            last.elapsed_ms = e.elapsed_ms;
        }
        if last.logger.is_empty() {
            last.logger = e.logger;
        }
        if last.dialect.is_none() {
            last.dialect = e.dialect;
        }
        return;
    }
    entries.push(e);
}

/// 从带日志前缀的行里找 SQL 起点（跳过时间戳 / logger）。
pub(super) fn find_sql_start(s: &str) -> Option<usize> {
    let low = s.to_ascii_lowercase();
    const KEYS: &[&str] = &[
        "select ",
        "select(",
        "select\n",
        "insert ",
        "update ",
        "delete ",
        "merge ",
        "with ",
        "replace ",
        "call ",
        "show ",
        "explain ",
        "truncate ",
        "alter ",
        "drop ",
    ];
    let mut best: Option<usize> = None;
    for k in KEYS {
        let mut from = 0usize;
        while let Some(rel) = low[from..].find(k) {
            let idx = from + rel;
            let prev_ok = idx == 0 || {
                let b = low.as_bytes()[idx - 1];
                !(b.is_ascii_alphanumeric() || b == b'_' || b == b'.' || b == b'$')
            };
            if prev_ok {
                best = Some(match best {
                    Some(b) => b.min(idx),
                    None => idx,
                });
                break;
            }
            from = idx + k.len();
        }
    }
    best
}

/// p6spy 默认单行格式：`时间|耗时|statement|connection..|url..|预编译SQL|带实参SQL`。
pub(super) fn parse_p6spy_line(line: &str) -> Option<Entry> {
    let parts: Vec<&str> = line.split('|').map(str::trim).collect();
    let idx = parts
        .iter()
        .position(|p| p.eq_ignore_ascii_case("statement"))?;
    let after = &parts[idx + 1..];
    let sql = after.iter().rev().find(|p| looks_like_sql(p))?;
    let mut e = complete_entry((*sql).trim().to_string(), None, "p6spy");
    if let Some(p) = parts
        .iter()
        .find(|p| p.to_ascii_lowercase().contains("took "))
    {
        e.elapsed_ms = parse_duration_ms(p);
    }
    if e.elapsed_ms.is_none()
        && let Some(ms) = parts.get(1).and_then(|p| p.parse::<u64>().ok())
    {
        e.elapsed_ms = Some(ms);
    }
    Some(e)
}

/// Spring JdbcTemplate 的 SQL 行：`Executing prepared SQL statement [select ...]` 等。
/// 返回 (marker 起始位置, SQL)。
pub(super) fn spring_sql_line(line: &str) -> Option<(usize, String)> {
    let low = line.to_ascii_lowercase();
    const MARKERS: &[&str] = &[
        "executing prepared sql statement",
        "executing sql query",
        "executing sql update",
        "executing sql statement",
    ];
    for m in MARKERS {
        if let Some(pos) = low.find(m) {
            let rest = line[pos + m.len()..].trim_start();
            if let Some(inner) = rest.strip_prefix('[')
                && let Some(close) = inner.rfind(']')
            {
                let sql = inner[..close].trim().to_string();
                if !sql.is_empty() {
                    return Some((pos, sql));
                }
            }
        }
    }
    None
}

/// Spring JdbcTemplate 参数行：
/// `Setting SQL statement parameter value: column index 1, parameter value [aaa], value class [java.lang.String], ...`
pub(super) fn parse_spring_param(line: &str) -> Option<(usize, Param)> {
    let low = line.to_ascii_lowercase();
    let idx_pos = low.find("column index")?;
    let rest = line[idx_pos + "column index".len()..].trim_start();
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let index: usize = digits.parse().ok()?;
    // 注意 `statement parameter value` 里也有 `parameter value`，要从 column index 之后找
    let pv_pos = low[idx_pos..].find("parameter value")? + idx_pos;
    let after = line[pv_pos + "parameter value".len()..].trim_start();
    let mut value = String::new();
    if let Some(inner) = after.strip_prefix('[') {
        let inner_low = inner.to_ascii_lowercase();
        if let Some(rel) = inner_low.find("], value class") {
            value = inner[..rel].trim().to_string();
        } else if let Some(end) = inner.find(']') {
            value = inner[..end].trim().to_string();
        }
    }
    let mut ty = String::new();
    if let Some(vc) = low.find("value class") {
        let after_vc = line[vc + "value class".len()..].trim_start();
        if let Some(inner) = after_vc.strip_prefix('[')
            && let Some(end) = inner.find(']')
        {
            let class = inner[..end].trim();
            ty = class.rsplit('.').next().unwrap_or(class).to_string();
        }
    }
    let ty = if ty.is_empty() { None } else { Some(ty) };
    Some((index, Param { value, ty }))
}

pub(super) fn flush_spring(entries: &mut Vec<Entry>, spring: &mut Option<(Entry, Vec<(usize, Param)>)>) {
    if let Some((mut e, mut ps)) = spring.take() {
        if !ps.is_empty() {
            ps.sort_by_key(|(i, _)| *i);
            e.parsed_params = Some(ps.into_iter().map(|(_, p)| p).collect());
        }
        push_entry(entries, e);
    }
}

/// p6spy 自定义格式的 `sql：select ...` / `sql:select ...` 行，返回 SQL 起点。
pub(super) fn custom_sql_start(line: &str) -> Option<usize> {
    let low = line.to_ascii_lowercase();
    let mut from = 0usize;
    while let Some(rel) = low[from..].find("sql：") {
        let pos = from + rel;
        let prev_ok = pos == 0 || !low.as_bytes()[pos - 1].is_ascii_alphanumeric();
        if prev_ok {
            return Some(pos + "sql：".len());
        }
        from = pos + "sql：".len();
    }
    for m in ["语句：", "语句:"] {
        if let Some(pos) = low.find(m) {
            return Some(pos + m.len());
        }
    }
    let trimmed_idx = line.len() - line.trim_start().len();
    let rest = &line[trimmed_idx..];
    if rest.to_ascii_lowercase().starts_with("sql:") {
        return Some(trimmed_idx + 4);
    }
    None
}

/// 解析本身已带实参 / 完整 SQL 的日志（p6spy、log4jdbc、jOOQ、EclipseLink、Spring JdbcTemplate）。
pub(super) fn parse_complete_sql(log: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let doc_low = strip_ansi(log).to_ascii_lowercase();
    let p6spy_like = doc_low.contains("p6spy")
        || doc_low.contains("sql耗时")
        || doc_low.contains("consume time");
    let mut last_elapsed: Option<u64> = None;
    let mut spring: Option<(Entry, Vec<(usize, Param)>)> = None;
    let mut jooq_pending: Option<Entry> = None;

    for raw in log.lines() {
        let line = clean_line(raw);
        if line.is_empty() {
            continue;
        }
        let low = line.to_ascii_lowercase();

        // Spring JdbcTemplate：参数行
        if low.contains("setting sql statement parameter value") {
            if let Some((_, params)) = spring.as_mut()
                && let Some((idx, p)) = parse_spring_param(&line)
            {
                params.push((idx, p));
            }
            continue;
        }
        // Spring JdbcTemplate：SQL 行
        if let Some((pos, sql)) = spring_sql_line(&line) {
            flush_spring(&mut entries, &mut spring);
            let mut e = new_entry(sql, &line[..pos]);
            e.dialect = Some("spring-jdbc".to_string());
            spring = Some((e, Vec::new()));
            continue;
        }
        // MyBatis-Plus P6Spy：`Consume Time:37 ms ... Execute SQL:select ...`
        if let Some(pos) = low.find("execute sql") {
            let after = line[pos + "execute sql".len()..].trim_start();
            if let Some(after_colon) = after.strip_prefix(':').or_else(|| after.strip_prefix('：'))
            {
                let sql = after_colon.trim();
                if !sql.is_empty() {
                    let elapsed = if low.contains("consume time") {
                        parse_duration_ms(&line)
                    } else {
                        last_elapsed.take()
                    };
                    last_elapsed = None;
                    let mut e = complete_entry(sql.to_string(), elapsed, "p6spy");
                    e.logger = extract_logger(&line[..pos]);
                    push_complete(&mut entries, e);
                    continue;
                }
            }
        }
        // log4jdbc：`jdbc.sqltiming - select ... {executed in 5 msec}`
        if low.contains("jdbc.sqltiming") || low.contains("jdbc.sqlonly") {
            let (marker, pos) = if let Some(p) = low.find("jdbc.sqltiming") {
                ("jdbc.sqltiming", p)
            } else {
                ("jdbc.sqlonly", low.find("jdbc.sqlonly").unwrap_or(0))
            };
            let rest = line[pos + marker.len()..].trim_start();
            let rest = rest
                .strip_prefix('-')
                .or_else(|| rest.strip_prefix(':'))
                .unwrap_or(rest)
                .trim_start();
            let mut sql = rest.to_string();
            let mut elapsed = None;
            if let Some(suf) = sql.to_ascii_lowercase().rfind("{executed in") {
                let suffix = sql[suf..].to_string();
                elapsed = parse_duration_ms(&suffix);
                sql = sql[..suf].trim().to_string();
            }
            if !sql.is_empty() {
                let mut e = complete_entry(sql, elapsed, "log4jdbc");
                e.logger = extract_logger(&line[..pos]);
                push_complete(&mut entries, e);
                continue;
            }
        }
        // jOOQ：`-> with bind values : select ...`（优先） / `Executing query : select ... ?`
        if low.contains("with bind values") {
            let pos = low.find("with bind values").unwrap_or(0);
            let rest = line[pos + "with bind values".len()..].trim_start();
            if let Some(after) = rest.strip_prefix(':') {
                let sql = after.trim();
                if !sql.is_empty() {
                    jooq_pending = None;
                    push_complete(&mut entries, complete_entry(sql.to_string(), None, "jooq"));
                    continue;
                }
            }
        }
        if low.contains("executing query") {
            let pos = low.find("executing query").unwrap_or(0);
            let rest = line[pos + "executing query".len()..].trim_start();
            if let Some(after) = rest.strip_prefix(':') {
                let sql = after.trim();
                if !sql.is_empty() {
                    if let Some(prev) = jooq_pending.take() {
                        push_complete(&mut entries, prev);
                    }
                    let mut e = complete_entry(sql.to_string(), None, "jooq");
                    e.logger = extract_logger(&line[..pos]);
                    jooq_pending = Some(e);
                    continue;
                }
            }
        }
        // EclipseLink：`SELECT ... WHERE (ID = ?) bind => [1, foo]`
        if let Some(pos) = low.find("bind =>") {
            let before = &line[..pos];
            if let Some(sql_idx) = find_sql_start(before) {
                let sql = before[sql_idx..].trim().to_string();
                let mut e = new_entry(sql, &before[..sql_idx]);
                e.dialect = Some("eclipselink".to_string());
                let tail = line[pos + "bind =>".len()..].trim();
                if let Some(open) = tail.find('[')
                    && let Some(close) = tail.rfind(']')
                    && open < close
                {
                    let inner = tail[open + 1..close].trim();
                    let ilow = inner.to_ascii_lowercase();
                    if !ilow.contains("parameter bound") && !ilow.contains("parameters bound") {
                        e.parsed_params = Some(parse_untyped_params(inner));
                    }
                }
                push_complete(&mut entries, e);
                continue;
            }
        }
        // EclipseLink 无参数：`... eclipselink.sql - SELECT ...`
        if low.contains("eclipselink.sql") {
            let pos = low.find("eclipselink.sql").unwrap_or(0);
            let rest = line[pos + "eclipselink.sql".len()..].trim_start();
            let rest = rest
                .strip_prefix('-')
                .or_else(|| rest.strip_prefix(':'))
                .unwrap_or(rest)
                .trim_start();
            if let Some(sql_idx) = find_sql_start(rest) {
                let sql = rest[sql_idx..].trim().to_string();
                if !sql.is_empty() {
                    let mut e = complete_entry(sql, None, "eclipselink");
                    e.logger = extract_logger(&line[..pos]);
                    push_complete(&mut entries, e);
                    continue;
                }
            }
        }
        // EclipseLink 默认日志：`[EL Fine]: sql: <时间>--...--SELECT ...`
        if low.contains("[el ") && low.contains("]: sql:") {
            let pos = low.find("]: sql:").unwrap_or(0);
            let rest = &line[pos + "]: sql:".len()..];
            if let Some(sql_idx) = find_sql_start(rest) {
                let sql = rest[sql_idx..].trim().to_string();
                if !sql.is_empty() {
                    let mut e = complete_entry(sql, None, "eclipselink");
                    e.logger = extract_logger(&line[..pos]);
                    push_complete(&mut entries, e);
                    continue;
                }
            }
        }
        // p6spy 自定义格式：`sql：select ...`（只在文档里确实有 p6spy / SQL耗时 时认）
        if p6spy_like && let Some(start) = custom_sql_start(&line) {
            let sql = line[start..].trim();
            if !sql.is_empty() {
                let elapsed = if low.contains("耗时") || low.contains("sql耗时") {
                    parse_duration_ms(&line)
                } else {
                    last_elapsed.take()
                };
                last_elapsed = None;
                push_complete(
                    &mut entries,
                    complete_entry(sql.to_string(), elapsed, "p6spy"),
                );
                continue;
            }
        }
        // p6spy 默认单行格式（含 `|` 分段）
        if line.contains('|')
            && let Some(e) = parse_p6spy_line(&line)
        {
            push_complete(&mut entries, e);
            continue;
        }
        // 记录耗时行，供下一条 SQL 使用（`SQL耗时：0 ms` / `Consume Time:...`）
        if (low.contains("sql耗时") || low.contains("consume time") || low.contains("took "))
            && let Some(ms) = parse_duration_ms(&line)
        {
            last_elapsed = Some(ms);
        }
    }
    if let Some(prev) = jooq_pending.take() {
        push_complete(&mut entries, prev);
    }
    flush_spring(&mut entries, &mut spring);
    entries
}

// ---------------------------------------------------------------- 入口

/// 逐行抽取 Preparing / Parameters 对，兼容 `==>`、时间戳、logger 名等前缀。
pub(super) fn parse_mybatis(log: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut current: Option<Entry> = None;
    for raw in log.lines() {
        let line = normalize_line(raw);
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(pos) = find_marker(line, "Preparing:") {
            if let Some(e) = current.take() {
                push_entry(&mut entries, e);
            }
            let prefix = line[..pos].to_string();
            let sql = line[pos + "Preparing:".len()..].trim().to_string();
            current = Some(new_entry(sql, &prefix));
            continue;
        }
        if let Some(pos) = find_marker(line, "Parameters:")
            && let Some(mut e) = current.take()
        {
            let values = line[pos + "Parameters:".len()..].trim().to_string();
            if e.params.is_some() {
                // 批量执行：同一个 Preparing 后面连续多行 Parameters，各是一组参数
                let mut next = e.clone();
                push_entry(&mut entries, e);
                next.params = Some(values);
                next.rows = None;
                next.elapsed_ms = None;
                current = Some(next);
            } else {
                e.params = Some(values);
                current = Some(e);
            }
            continue;
        }
        // 结果行：<== Total: 1 / Updates: 2 / Time: 12 ms
        if let Some(e) = current.as_mut() {
            if e.rows.is_none() {
                e.rows = parse_rows(line);
            }
            if e.elapsed_ms.is_none() {
                e.elapsed_ms = parse_duration_ms(line);
            }
        }
    }
    if let Some(e) = current {
        push_entry(&mut entries, e);
    }
    entries
}

pub(super) fn parse_entries(log: &str) -> Vec<Entry> {
    let sharding = parse_sharding(log);
    if !sharding.is_empty() {
        return sharding;
    }
    if is_hibernate_log(log) {
        return parse_hibernate(log);
    }
    let mybatis = parse_mybatis(log);
    if !mybatis.is_empty() {
        return mybatis;
    }
    parse_complete_sql(log)
}

pub(super) fn detect_dialect(log: &str) -> String {
    let cleaned = strip_ansi(log);
    let low = cleaned.to_ascii_lowercase();
    let dialect = if is_hibernate_log(&cleaned) {
        "hibernate"
    } else if low.contains("actual sql") {
        "sharding"
    } else if low.contains("p6spy")
        || low.contains("|statement|")
        || low.contains("sql耗时")
        || low.contains("consume time")
    {
        "p6spy"
    } else if low.contains("log4jdbc")
        || low.contains("jdbc.sqltiming")
        || low.contains("jdbc.sqlonly")
    {
        "log4jdbc"
    } else if low.contains("eclipselink") || (low.contains("[el ") && low.contains("]: sql:")) {
        "eclipselink"
    } else if low.contains("executing query") || low.contains("with bind values") {
        "jooq"
    } else if low.contains("springframework.jdbc")
        || low.contains("executing prepared sql statement")
        || low.contains("sql statement parameter value")
    {
        "spring-jdbc"
    } else if low.contains("druid") {
        "druid"
    } else {
        "mybatis"
    };
    dialect.to_string()
}

pub(super) fn push_entry(entries: &mut Vec<Entry>, e: Entry) {
    if entries.len() < MAX_ENTRIES && !e.sql.is_empty() {
        entries.push(e);
    }
}
