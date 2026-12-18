//! 让控制台里的 MyBatis 日志行变成可点击的链接（Plugin API 1.21 起）。
//!
//! 0.3.0 给过控制台高亮，解决的只是「看得清」。真要拿去用，还是得手动
//! 选中 → 复制 → 切到面板 → 粘贴。`host::set_console_links` 允许插件把一段
//! 正则绑到自己的命令上：点一下命中行，IDE 就带着那一行的文本调用命令，
//! 插件直接还原并打开面板。
//!
//! 关键在于插件**依然拿不到控制台内容**：匹配由宿主做，只有用户主动点击
//! 的那一行才作为命令参数传进来。所以不新增任何读取权限。
//!
//! 和高亮规则分开下发：高亮由 `console.rs` 管，这里只管「可点击」。

use openidea_plugin::{ConsoleLinkRule, host};

/// 与 plugin.toml 的 `[contributes.settings]` 里的 `consoleLinks` 对应。
pub const SETTING_KEY: &str = "consoleLinks";
/// 点击命中行后要执行的命令，须在 `[[contributes.commands]]` 里声明。
pub const COMMAND: &str = "restore-console-line";

/// 一次性把链接规则下发到宿主。`enabled = false` 时下发空列表，
/// 把上一个版本留下的规则清掉。宿主不支持（API < 1.21）时返回错误，
/// 插件照常工作，只是控制台里点不动。
pub fn apply(enabled: bool) -> Result<(), openidea_plugin::Error> {
    let rules = if enabled { rules() } else { Vec::new() };
    host::set_console_links(&rules)
}

fn rule(pattern: &str, tooltip: &str, fg: &str) -> ConsoleLinkRule {
    ConsoleLinkRule {
        pattern: pattern.to_string(),
        // 宿主按 JavaScript 正则匹配，**不支持 `(?i)` 这类内联标志**；
        // 写进 pattern 会让整批规则被拒绝，必须用这个字段。
        ignore_case: true,
        command: COMMAND.to_string(),
        // 不写 argument：宿主把命中的整行当参数传进来，插件再自己剥日志前缀。
        argument: None,
        tooltip: Some(tooltip.to_string()),
        foreground: Some(fg.to_string()),
        styles: vec!["underline".to_string()],
        enabled: true,
    }
}

/// Preparing 和 Parameters 都挂链接。
///
/// 只要缓存了控制台输出（`run.output`），点任意一行都会把同组的
/// `Preparing` + 紧随的 `Parameters` 拼回整段来还原，所以点哪一行都行。
/// 没有缓存时点 Parameters 行还原不出东西，会给出明确提示而不是没反应。
///
/// 规则都不锚定行首：标准 logback / p6spy 输出的行前面带时间戳、线程、
/// logger（`... selectPendingForUpdate -==>  Preparing: ...`），锚定 `^`
/// 的写法一条都匹配不上。
fn rules() -> Vec<ConsoleLinkRule> {
    vec![
        rule(
            // 从 Preparing: 到行尾整段 SQL 都挂链接：可点区域明显，点 SQL 也行。
            r"\bpreparing:.*",
            "点击还原并复制这条 SQL（自动带上对应的 Parameters）",
            "bright-blue",
        ),
        rule(
            r"==>\s*parameters:.*",
            "点击还原并复制这条 SQL（自动带上对应的 Preparing）",
            "bright-cyan",
        ),
    ]
}

/// 取出宿主传给 `restore-console-line` 的整行日志。
///
/// 从控制台链接触发时，宿主传的是一段 JSON（API 1.21）：
/// `{ "text": <正则匹配到的片段>, "line": <整行>, "argument": <规则里的固定参数或 null> }`。
/// 还原必须拿整行，匹配片段只有 `Preparing: s` 这么一小截。裸行（老宿主或单测）
/// 原样返回。
pub fn line_from_argument(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with('{')
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed)
    {
        if let Some(line) = v.get("line").and_then(|x| x.as_str()) {
            return crate::restore::strip_ansi(line);
        }
        if let Some(text) = v.get("text").and_then(|x| x.as_str()) {
            return crate::restore::strip_ansi(text);
        }
    }
    crate::restore::strip_ansi(raw)
}

/// 从宿主传来的整行里剥掉时间戳 / 线程 / logger 前缀，只留 `==> Preparing: ...` 开始的正文。
///
/// 宿主的模式匹配是**整行**传进来的，所以这里必须把前缀削干净，
/// 否则还原逻辑会因为前面那坨 `2026-11-13 10:00:00.123 DEBUG 1 --- [main] c.e.X :`
/// 找不到 `Preparing:` 标记。
pub fn strip_prefix(line: &str) -> &str {
    let line = line.trim_end_matches(['\r', '\n']);
    let Some(pos) = find_marker(line) else {
        return line.trim();
    };
    // `==>` 可以出现在标记前，一起带上，还原逻辑认得它。
    let head = line[..pos].trim_end();
    let start = match head.strip_suffix("==>") {
        Some(rest) => rest.len(),
        None => pos,
    };
    line[start..].trim()
}

/// 找 `Preparing:` / `Parameters:` 标记的起始字节位置（大小写不敏感）。
fn find_marker(line: &str) -> Option<usize> {
    let lower = line.to_ascii_lowercase();
    ["preparing:", "parameters:"]
        .iter()
        .filter_map(|m| lower.find(m))
        .min()
}

// ---------------------------------------------------------------- 控制台输出配对

/// 去 ANSI 转义并去掉首尾空白。
fn clean(raw: &str) -> String {
    crate::restore::strip_ansi(raw.trim())
}

/// 一行的正文：剥掉时间戳 / 线程 / logger 前缀，留下 `==> Preparing:` 之类的部分。
fn body(clean_line: &str) -> String {
    strip_prefix(clean_line).to_string()
}

/// 正文是不是 Preparing 行。
pub fn is_preparing_line(body: &str) -> bool {
    body.to_ascii_lowercase().contains("preparing:")
}

/// 正文是不是 Parameters 行。
pub fn is_parameters_line(body: &str) -> bool {
    body.to_ascii_lowercase().contains("parameters:")
}

/// `<== Total:` / `<== Updates:` —— 一组的结束行，也带着影响行数。
fn total_line(clean_line: &str) -> Option<String> {
    let low = clean_line.to_ascii_lowercase();
    let idx = low.find("<==")?;
    let rest = &low[idx..];
    if rest.contains("total:") || rest.contains("updates:") {
        Some(clean_line[idx..].trim().to_string())
    } else {
        None
    }
}

/// `<== Columns:` / `<== Row:` —— 查询结果明细，跳过即可（只需要行数）。
fn data_line(clean_line: &str) -> bool {
    let low = clean_line.to_ascii_lowercase();
    let Some(idx) = low.find("<==") else {
        return false;
    };
    let rest = &low[idx..];
    rest.contains("columns:") || rest.contains("row:")
}

/// 在一段控制台输出里找到被点击的那一行，把同组的行拼成可直接还原的输入：
/// `Preparing` 行 + 紧随的 `Parameters` 行（批量执行时可能有多行）+ 结束的
/// `<== Total:` / `<== Updates:` 行。每行都已剥掉日志前缀。
///
/// 点的是 Parameters 行时，往前找最近的 Preparing 行（遇到上一组的结束行就停，
/// 不跨组）。同一条语句在循环里重复出现时，取最新的一条。
///
/// 找不到（未授权 `run.output`、日志在订阅前就已输出、或点击的内容已滚出缓存）
/// 时返回 `None`，由调用方退回「只还原被点的这一行」。
pub fn paired_block(lines: &[String], clicked_body: &str) -> Option<String> {
    let target = clicked_body.trim();
    if target.is_empty() {
        return None;
    }

    let idx = (0..lines.len()).rev().find(|&i| {
        let cleaned = clean(&lines[i]);
        !cleaned.is_empty() && body(&cleaned) == target
    })?;

    // 起点：Preparing 就是自己；Parameters 往前找最近的 Preparing，
    // 中途遇到上一组的结束行（`<== Total:`）就说明这条 Parameters 找不到归属。
    let clicked_clean = clean(&lines[idx]);
    let clicked_body_clean = body(&clicked_clean);
    let start = if is_preparing_line(&clicked_body_clean) {
        idx
    } else {
        let floor = idx.saturating_sub(200);
        let mut found = None;
        for i in (floor..idx).rev() {
            let cleaned = clean(&lines[i]);
            if cleaned.is_empty() {
                continue;
            }
            if is_preparing_line(&body(&cleaned)) {
                found = Some(i);
                break;
            }
            if total_line(&cleaned).is_some() {
                break;
            }
        }
        found?
    };
    if !is_preparing_line(&body(&clean(&lines[start]))) {
        return None;
    }

    let mut out: Vec<String> = vec![body(&clean(&lines[start]))];
    for raw in &lines[start + 1..] {
        let cleaned = clean(raw);
        if cleaned.is_empty() {
            continue;
        }
        let b = body(&cleaned);
        if is_parameters_line(&b) {
            out.push(b);
        } else if let Some(total) = total_line(&cleaned) {
            out.push(total);
            break;
        } else if data_line(&cleaned) {
            // `<== Columns:` / `<== Row:` 是结果明细，跳过，继续等 Total 行。
            continue;
        } else {
            // 其他日志行：这一组到此为止。
            break;
        }
    }
    Some(out.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::mock::MockHost;

    const LINE: &str = "2026-11-13 10:00:00.123 DEBUG 1 --- [main] c.e.mapper.UserMapper.selectById : ==>  Preparing: select * from user where id = ?";

    #[test]
    fn rules_are_non_empty_and_enabled() {
        let r = rules();
        assert!(!r.is_empty(), "链接规则不应该被删空");
        assert!(r.iter().all(|x| x.enabled && !x.pattern.is_empty()));
        // 宿主不接受内联标志；带上会让整批规则 invalid。
        assert!(r.iter().all(|x| !x.pattern.contains("(?")));
        assert!(r.iter().all(|x| x.ignore_case));
        assert!(r.iter().all(|x| x.command == COMMAND));
    }

    #[test]
    fn the_host_argument_is_json_and_the_whole_line_is_used() {
        // 宿主实际传的 JSON：text 只是正则匹配到的片段，line 才是整行。
        let arg = r#"{"text":"Preparing: s","line":"2026-12-17 15:50:50.180 DEBUG 49752 INSURANCE-FILEHANDING [N/A] [scheduling-1] com.fingard.insurance.filehanding.dao.keeprecord.ArchiveRelationTaskMapper.selectPendingForUpdate -==>  Preparing: select * from t_archive_relation_task where consumetype = ? order by createdon asc limit ? for update skip locked","argument":null}"#;
        let line = line_from_argument(arg);
        assert!(
            line.starts_with("2026-12-17"),
            "应取 line 字段而不是 text：{line}"
        );
        let stripped = strip_prefix(&line);
        assert_eq!(
            stripped,
            "==>  Preparing: select * from t_archive_relation_task where consumetype = ? order by createdon asc limit ? for update skip locked"
        );
    }

    #[test]
    fn a_bare_line_is_accepted_as_is() {
        assert_eq!(line_from_argument(LINE), LINE);
        assert_eq!(line_from_argument("not json"), "not json");
    }

    #[test]
    fn settings_key_matches_schema() {
        let schema = include_str!("../settings.schema.json");
        assert!(
            schema.contains(&format!("\"{SETTING_KEY}\"")),
            "设置键 {SETTING_KEY} 没在 settings.schema.json 里声明"
        );
    }

    #[test]
    fn a_input_line_keeps_its_body_and_drops_the_prefix() {
        let stripped = strip_prefix(LINE);
        assert!(
            stripped.starts_with("==>"),
            "应保留 ==> 标记，实际：{stripped}"
        );
        assert!(stripped.contains("Preparing: select * from user where id = ?"));
        assert!(!stripped.contains("DEBUG"), "日志前缀应被剥掉");
        assert!(!stripped.contains("[main]"));
    }

    #[test]
    fn a_bare_line_has_nothing_to_strip() {
        let line = "==> Parameters: 7(Long)";
        assert_eq!(strip_prefix(line), line);
    }

    #[test]
    fn the_earliest_marker_wins() {
        // 极端情况：两边都出现，取靠前的那个，正文整体保留。
        let line = "Preparing: select 'Parameters:' from t";
        assert_eq!(strip_prefix(line), line);
    }

    #[test]
    fn lowercase_and_padded_lines_work() {
        let line = "  ==>  parameters: 7(Long), 'a'(String)  ";
        assert_eq!(strip_prefix(line), "==>  parameters: 7(Long), 'a'(String)");
    }

    #[test]
    fn a_line_without_a_marker_is_returned_trimmed() {
        assert_eq!(strip_prefix("  hello world \n"), "hello world");
    }

    #[test]
    fn disabling_sends_an_empty_rule_list() {
        let mock = MockHost::install();
        // 宿主只接受「本插件自己声明过的命令」，测试里先把它登记进去。
        mock.on_own_command(COMMAND, |arg| Ok(arg.map(str::to_owned)));
        apply(true).unwrap();
        assert_eq!(mock.console_links().len(), rules().len());
        apply(false).unwrap();
        assert!(mock.console_links().is_empty(), "关掉开关应清空宿主侧规则");
    }
}
