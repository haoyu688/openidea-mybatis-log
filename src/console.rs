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
pub fn apply(enabled: bool) -> Result<(), openidea_plugin::Error> {
    let rules = if enabled { rules() } else { Vec::new() };
    host::set_console_rules(&rules)
}

fn rule(pattern: &str, fg: Option<&str>, styles: &[&str], whole_line: bool) -> ConsoleRule {
    rule_with_case(pattern, true, fg, styles, whole_line)
}

fn rule_with_case(
    pattern: &str,
    ignore_case: bool,
    fg: Option<&str>,
    styles: &[&str],
    whole_line: bool,
) -> ConsoleRule {
    ConsoleRule {
        pattern: pattern.to_string(),
        ignore_case,
        foreground: fg.map(str::to_string),
        background: None,
        styles: styles.iter().map(|s| s.to_string()).collect(),
        whole_line,
        enabled: true,
    }
}

/// 规则顺序即优先级：先按行分类（Preparing / Parameters / Total / 异常），
/// 再给 SQL 关键字分色，避免整行颜色被关键字规则盖掉。
///
/// 不追求控制台里还原出完整语法高亮：这里只做三类有用信号——
/// 哪行是语句、哪行是参数、哪行是结果或报错。规则越多越花，反而看不清日志。
fn rules() -> Vec<ConsoleRule> {
    vec![
        // 整行级：不锚定行首，标准 logback / p6spy 的时间戳、线程、logger 前缀也能命中。
        // 注意：宿主用 JavaScript 正则，**不支持 `(?i)`**，大小写靠 ignore_case。
        rule(r"\bpreparing\s*:", Some("bright-blue"), &["bold"], true),
        rule(r"==>\s*parameters\b", Some("bright-cyan"), &[], true),
        rule(
            r"<==\s*(?:total|updates)\s*:",
            Some("bright-green"),
            &[],
            true,
        ),
        rule(
            r"^\s*(?:total|updates)\s*:",
            Some("bright-green"),
            &[],
            true,
        ),
        // SQL 异常、连接池耗尽、死锁：整行标红加粗。
        rule(
            r"(SQLSyntaxErrorException|SQLIntegrityConstraintViolationException|CommunicationsException|PoolExhausted|Deadlock|Timeout waiting)",
            Some("red"),
            &["bold"],
            true,
        ),
        // 只给 DML / 子句关键字分色，不动整行。
        rule(
            r"\b(SELECT|INSERT|UPDATE|DELETE|MERGE|WITH)\b",
            Some("bright-magenta"),
            &["bold"],
            false,
        ),
        rule(
            r"\b(FROM|JOIN|WHERE|GROUP BY|ORDER BY|HAVING|LIMIT|ON)\b",
            Some("blue"),
            &[],
            false,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_are_non_empty_and_enabled() {
        let r = rules();
        assert!(r.len() >= 6, "规则不应该被删空");
        assert!(r.iter().all(|x| x.enabled && !x.pattern.is_empty()));
    }

    #[test]
    fn whole_line_rules_come_first() {
        let r = rules();
        // 前四条（含 Total / Updates 两条写法）是整行级分类。
        let whole: Vec<_> = r.iter().take(4).collect();
        assert!(whole.iter().all(|x| x.whole_line));
    }

    #[test]
    fn patterns_are_javascript_safe_and_lines_need_no_leading_marker() {
        let r = rules();
        // 宿主用 JavaScript 正则：不允许内联标志（`(?i)` 等），带上会让整批规则 invalid。
        for x in &r {
            for flag in ["(?i", "(?m", "(?s", "(?x", "(?-"] {
                assert!(!x.pattern.contains(flag), "不能用内联标志：{}", x.pattern);
            }
        }
        // 行首分类规则不锚定 `^`，标准日志的 时间戳/线程/logger 前缀也能命中。
        assert!(r[0].pattern.contains("preparing") && !r[0].pattern.starts_with('^'));
        assert!(r.iter().take(3).all(|x| x.ignore_case));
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
