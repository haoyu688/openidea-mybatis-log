//! 在 IDE 的 Run / Debug 控制台里直接给 MyBatis 日志上色（Plugin API 1.12 起）。
//!
//! 插件本身只看面板里的文本，但 MyBatis 的日志是打在控制台的。1.12 的
//! `host::set_console_rules` 让插件给宿主一段正则 + 颜色，由 IDE 自己去匹配
//! 控制台输出——插件始终拿不到日志内容，也就没有新增任何读取权限。
//!
//! 只在启动（`init`）时下发一次；同一份规则重复下发会覆盖，不会叠加。

use openidea_plugin::{ConsoleRule, host};

/// 与 plugin.toml 的 `[contributes.settings]` 里的 `consoleHighlight` 对应。
pub const SETTING_KEY: &str = "consoleHighlight";

/// 一次性把控制台规则下发到宿主。`enabled = false` 时下发空列表，
/// 等于把上一个版本留下的规则清掉；宿主不支持（API < 1.12）时返回错误，
/// 插件照常工作，只是控制台没有颜色。
pub fn apply(enabled: bool) {
    let rules = if enabled { rules() } else { Vec::new() };
    let _ = host::set_console_rules(&rules);
}

fn rule(pattern: &str, fg: Option<&str>, styles: &[&str], whole_line: bool) -> ConsoleRule {
    ConsoleRule {
        pattern: pattern.to_string(),
        ignore_case: false,
        foreground: fg.map(str::to_string),
        background: None,
        styles: styles.iter().map(|s| s.to_string()).collect(),
        whole_line,
        enabled: true,
    }
}

/// 规则顺序即优先级：整行级规则在前，关键字规则在后。
fn rules() -> Vec<ConsoleRule> {
    vec![
        // 整行级：能一眼分出「准备语句 / 参数 / 结果」三类，不必逐字读。
        rule(r"^\s*(Preparing|==>\s*Preparing)\b", Some("bright-blue"), &["bold"], true),
        rule(r"^\s*==>\s*Parameters\b", Some("bright-cyan"), &[], true),
        rule(r"^\s*(<==\s*)?(Total|Updates)\s*:", Some("bright-green"), &[], true),
        rule(r"^\s*==>\s*===>\s*Preparing", Some("bright-blue"), &["bold"], true),
        // 关键错误：SQL 异常、连接池耗尽，整行标红并加粗。
        rule(
            r"(SQLSyntaxErrorException|SQLIntegrityConstraintViolationException|CommunicationsException|PoolExhausted|Deadlock|Timeout waiting)",
            Some("red"),
            &["bold"],
            true,
        ),
        // 风险写法：无 WHERE 的修改语句，与面板里的静态风险提示对齐。
        rule(r"\b(UPDATE|DELETE)\s+\S+", None, &["bold"], false),
        // 关键字只给颜色，不动整行，避免把正常语句涂成一片。
        rule(r"\b(SELECT|INSERT|UPDATE|DELETE|MERGE|WITH)\b", Some("bright-magenta"), &["bold"], false),
        rule(r"\b(FROM|JOIN|WHERE|GROUP BY|ORDER BY|HAVING|LIMIT|ON)\b", Some("blue"), &[], false),
        rule(r"\bVALUES\b", Some("cyan"), &[], false),
        rule(r"\b(NULL|true|false)\b", Some("bright-black"), &[], false),
        // 参数回填后长这样：'abc'、123，给个弱化色，读 SQL 时不被数字打断。
        rule(r"'[^']*'", Some("green"), &[], false),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_are_non_empty_and_enabled() {
        let r = rules();
        assert!(r.len() >= 8, "规则不应该被删空");
        assert!(r.iter().all(|x| x.enabled && !x.pattern.is_empty()));
    }

    #[test]
    fn whole_line_rules_come_first() {
        let r = rules();
        // 前四条是整行级：先按行分类，再谈关键字着色。
        let whole: Vec<_> = r.iter().take(4).collect();
        assert!(whole.iter().all(|x| x.whole_line));
    }

    #[test]
    fn settings_key_matches_schema() {
        // 设置项声明在 settings.schema.json 里；键名写错等于开关点不动。
        let schema = include_str!("../settings.schema.json");
        assert!(
            schema.contains(&format!("\"{SETTING_KEY}\"")),
            "设置键 {SETTING_KEY} 没在 settings.schema.json 里声明"
        );
    }
}
