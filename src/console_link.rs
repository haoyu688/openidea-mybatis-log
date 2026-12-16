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
pub fn apply(enabled: bool) {
    let rules = if enabled { rules() } else { Vec::new() };
    let _ = host::set_console_links(&rules);
}

fn rule(pattern: &str, tooltip: &str, fg: &str) -> ConsoleLinkRule {
    ConsoleLinkRule {
        pattern: pattern.to_string(),
        ignore_case: false,
        command: COMMAND.to_string(),
        // 不写 argument：宿主把命中的整行当参数传进来，插件再自己剥日志前缀。
        argument: None,
        tooltip: Some(tooltip.to_string()),
        foreground: Some(fg.to_string()),
        styles: vec!["underline".to_string()],
        enabled: true,
    }
}

/// 只给 Preparing 行挂链接。
///
/// 一开始也想让 Parameters 行可点，但还原必须以 SQL 本身为起点：单独点一行
/// 参数没有语句可附着，还原出来是空的。与其让用户点一下没反应，不如不挂。
/// 两条规则都是为了兜住不同的日志前缀写法（有无 `==>`、大小写）。
fn rules() -> Vec<ConsoleLinkRule> {
    vec![
        rule(
            r"^(?:\s*\S+\s+)?(?:==>\s+)?Preparing:",
            "点击还原这条 SQL",
            "bright-blue",
        ),
        // 带时间戳的行前面还有一大堆前缀，用一个更宽的写法兜住。
        rule(
            r"(?i)\bpreparing:\s*\S",
            "点击还原这条 SQL",
            "bright-blue",
        ),
    ]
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

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::mock::MockHost;

    const LINE: &str = "2026-11-13 10:00:00.123 DEBUG 1 --- [main] c.e.mapper.UserMapper.selectById : ==>  Preparing: select * from user where id = ?";

    #[test]
    fn rules_are_non_empty_and_enabled() {
        let r = rules();
        assert!(r.len() >= 2, "链接规则不应该被删空");
        assert!(r.iter().all(|x| x.enabled && !x.pattern.is_empty()));
        assert!(r.iter().all(|x| x.command == COMMAND));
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
        assert!(stripped.starts_with("==>"), "应保留 ==> 标记，实际：{stripped}");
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
        apply(true);
        assert_eq!(mock.console_links().len(), rules().len());
        apply(false);
        assert!(mock.console_links().is_empty(), "关掉开关应清空宿主侧规则");
    }
}
