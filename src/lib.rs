//! MyBatis Log — 把 MyBatis 控制台日志还原成可执行 SQL 的 OpenIDEA 插件。
//!
//! WASM 侧只做三件事：读当前编辑器的选中文本、调用纯文本还原逻辑、把结果推给
//! 沙箱面板。界面全部由 `web/index.html` 渲染。不读项目文件、不写文件、不联网。
//!
//! 插件实例随时会被 IDE 回收再重建，所以持久状态一律放 `host::storage`，
//! 且每个入口都先 `ensure_loaded()`；还原结果不从存储读，init 时重算即可（纯文本，微秒级）。

mod console;
mod console_link;
mod restore;
mod run_buffer;

use openidea_plugin::{
    Context, Error, Event, EventKind, Invocation, NotificationLevel, Plugin, RunOutputEvent,
    StatusItem, host, register_plugin,
    views::{View, ViewEvent, Viewport, Views},
};
use restore::{MAX_INPUT_BYTES, Options, Restored, restore as restore_log, truncate_utf8};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// 与 plugin.toml 的 `[[contributes.views]] id` 一致。
const VIEW: &str = "mybatis-log";
const KEY_STATE: &str = "jiusi.mybatis-log:state";
/// 与 plugin.toml 的 `[[contributes.statusBar]] id` 一致。
const STATUS_ID: &str = "jiusi.mybatis-log.count";
const MAX_HISTORY: usize = 30;
/// 单条历史最多留 32 KiB，避免 storage 被一整份控制台输出撑爆。
const MAX_HISTORY_BYTES: usize = 32 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct HistoryItem {
    label: String,
    text: String,
    /// 由「停止输入自动保存」产生；连续修改时合并成一条，不刷屏。
    auto: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct State {
    /// 面板输入框里的内容，重开面板时据此重算结果。
    input: String,
    options: Options,
    history: Vec<HistoryItem>,
    show_status: bool,
    max_history: usize,
}

impl Default for State {
    fn default() -> Self {
        Self {
            input: String::new(),
            options: Options::default(),
            history: Vec::new(),
            show_status: true,
            max_history: 10,
        }
    }
}

impl State {
    /// 首次运行时从设置面板取默认值（状态栏、历史条数）；还原选项一律在面板里调，
    /// 之后以本机 storage 为准，避免两处开关各改各的。
    fn from_settings() -> Self {
        Self {
            show_status: host::setting_bool("showStatusBar").unwrap_or(true),
            max_history: host::setting_number("maxHistory")
                .map(|n| (n as usize).clamp(1, MAX_HISTORY))
                .unwrap_or(10),
            ..Self::default()
        }
    }

    fn normalize(mut self) -> Self {
        self.options = self.options.normalize();
        self.max_history = self.max_history.clamp(1, MAX_HISTORY);
        let input = truncate_utf8(&self.input, MAX_INPUT_BYTES).to_string();
        self.input = input;
        for item in &mut self.history {
            let text = truncate_utf8(&item.text, MAX_HISTORY_BYTES).to_string();
            item.text = text;
        }
        self.history.truncate(self.max_history);
        self
    }
}

#[derive(Default)]
pub struct MybatisLog {
    state: State,
    /// 还原结果只在内存里；init 时用 state.input 重算，不必存进 storage。
    results: Vec<Restored>,
    notes: Vec<String>,
    source: String,
    loaded: bool,
    /// 最近的控制台输出（`run-output` 事件，需要 `run.output`）：点击日志行时
    /// 用来把 Preparing 与紧随的 Parameters 行拼回一整段。只在内存里。
    run_buffer: run_buffer::RunBuffer,
}

impl MybatisLog {
    fn load(&mut self) {
        self.state = host::storage::get(KEY_STATE)
            .ok()
            .flatten()
            .and_then(|s| serde_json::from_str::<State>(&s).ok())
            .unwrap_or_else(State::from_settings)
            .normalize();
        self.loaded = true;
    }

    fn ensure_loaded(&mut self) {
        if !self.loaded {
            self.load();
        }
    }

    fn save(&self) {
        if let Ok(s) = serde_json::to_string(&self.state) {
            let _ = host::storage::set(KEY_STATE, &s);
        }
    }

    fn recompute(&mut self) {
        let (results, notes) = restore_log(&self.state.input, &self.state.options);
        self.results = results;
        self.notes = notes;
    }

    fn snapshot(&self) -> Value {
        json!({
            "type": "snapshot",
            "input": self.state.input,
            "options": self.state.options,
            "results": self.results,
            "notes": self.notes,
            "history": self.state.history,
            "source": self.source,
            "maxHistory": self.state.max_history,
        })
    }

    fn push(&self) {
        let _ = host::post_view_message(VIEW, &self.snapshot().to_string());
    }

    fn update_status(&self) {
        if !self.state.show_status {
            host::remove_status_item(STATUS_ID);
            return;
        }
        let text = if self.results.is_empty() {
            "SQL —".to_string()
        } else {
            format!("SQL · {}", self.results.len())
        };
        host::set_status_item(
            STATUS_ID,
            &StatusItem {
                text,
                tooltip: Some("点击还原当前编辑器选中的 MyBatis 日志".to_string()),
                command: Some("restore-selection".to_string()),
            },
        );
    }

    /// 历史标签要能一眼分辨：用还原后的 SQL 类型、条数与开头，而不是日志时间戳前缀。
    fn history_label(&self, text: &str) -> String {
        if let Some(first) = self.results.first() {
            let mut sql: String = first.sql.chars().take(40).collect();
            if first.sql.chars().count() > 40 {
                sql.push('…');
            }
            return format!("{} · {} 条 · {}", first.kind, self.results.len(), sql);
        }
        let first_line = text
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("")
            .trim();
        let mut label: String = first_line.chars().take(40).collect();
        if first_line.chars().count() > 40 {
            label.push('…');
        }
        if label.is_empty() {
            label = "（空日志）".to_string();
        }
        label
    }

    /// 记一条历史：相同文本不重复；连续自动保存合并成一条，手动保存另起一条。
    fn add_history(&mut self, text: &str, auto: bool) {
        if text.trim().is_empty() {
            return;
        }
        let text = truncate_utf8(text, MAX_HISTORY_BYTES).to_string();
        if self.state.history.first().is_some_and(|h| h.text == text) {
            return;
        }
        let label = self.history_label(&text);
        let item = HistoryItem { label, text, auto };
        if auto && self.state.history.first().is_some_and(|h| h.auto) {
            self.state.history[0] = item;
            return;
        }
        self.state.history.insert(0, item);
        self.state.history.truncate(self.state.max_history);
    }

    fn set_input(&mut self, text: &str, remember: bool, auto: bool, source: &str) {
        let input = truncate_utf8(text, MAX_INPUT_BYTES).to_string();
        self.state.input = input.clone();
        self.source = source.to_string();
        self.recompute();
        if remember {
            self.add_history(&input, auto);
        }
        self.save();
        self.update_status();
        self.push();
    }

    fn clear(&mut self) {
        self.set_input("", false, false, "");
    }

    /// 把「全部还原结果」拼成可执行 SQL，供通知里的「复制」按钮和命令用。
    fn all_sql(&self) -> String {
        let mut text = String::new();
        for item in &self.results {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&item.sql);
            if !item.sql.trim_end().ends_with(';') {
                text.push(';');
            }
        }
        text
    }

    fn set_option(&mut self, key: &str, value: &Value) {
        let changed = match key {
            "pretty" => value.as_bool().map(|v| {
                self.state.options.pretty = v;
            }),
            "uppercaseKeywords" => value.as_bool().map(|v| {
                self.state.options.uppercase_keywords = v;
            }),
            "semicolon" => value.as_bool().map(|v| {
                self.state.options.semicolon = v;
            }),
            "quote" => value.as_str().map(|v| {
                self.state.options.quote = v.to_string();
            }),
            "nullLiteral" => value.as_str().map(|v| {
                self.state.options.null_literal = v.to_string();
            }),
            _ => None,
        };
        if changed.is_some() {
            self.state.options = self.state.options.clone().normalize();
            self.recompute();
            self.save();
            self.push();
        }
    }

    fn on_message(&mut self, text: &str) {
        let msg: Value = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(_) => return,
        };
        let kind = msg.get("type").and_then(Value::as_str).unwrap_or("");
        if kind != "init" {
            self.ensure_loaded();
        }
        match kind {
            "init" => {
                self.load();
                self.recompute();
                self.update_status();
                // 面板打开时再下一次规则也无妨（覆盖同一份，不叠加）；
                // 关键是 activate 里已经下过一次，用户不开面板也能点控制台。
                self.apply_console_integrations();
                self.push();
            }
            "restore" => {
                if let Some(text) = msg.get("text").and_then(Value::as_str) {
                    let remember = msg
                        .get("remember")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let auto = msg.get("auto").and_then(Value::as_bool).unwrap_or(false);
                    self.set_input(text, remember, auto, "面板输入");
                }
            }
            "setOption" => {
                if let Some(key) = msg.get("key").and_then(Value::as_str) {
                    self.set_option(key, &msg["value"]);
                }
            }
            "clear" => self.clear(),
            "history" => {
                if let Some(i) = msg.get("index").and_then(Value::as_u64)
                    && let Some(item) = self.state.history.get(i as usize)
                {
                    let text = item.text.clone();
                    self.set_input(&text, false, false, "历史记录");
                }
            }
            "deleteHistory" => {
                if let Some(i) = msg.get("index").and_then(Value::as_u64) {
                    let i = i as usize;
                    if i < self.state.history.len() {
                        self.state.history.remove(i);
                        self.save();
                        self.push();
                    }
                }
            }
            _ => {}
        }
    }
}

/// 读当前编辑器：有选中就读选中文本，只有光标时读整篇（常见于直接打开 .log 文件）。
fn read_editor_text(ctx: &Invocation) -> Result<String, Error> {
    let editor = ctx
        .editor()
        .ok_or_else(|| Error::Failed("请先打开一个编辑器，再执行还原".to_string()))?;
    let doc = editor.document().map_err(friendly)?;
    let selections = editor.selections().map_err(friendly)?;
    let mut parts: Vec<String> = Vec::new();
    for range in &selections {
        if let Some(text) = doc.text_in(*range)
            && !text.is_empty()
        {
            parts.push(text.to_string());
        }
    }
    if parts.is_empty() {
        Ok(doc.text)
    } else {
        Ok(parts.join("\n"))
    }
}

fn friendly(e: Error) -> Error {
    match e {
        Error::Denied(_) => Error::Failed(
            "缺少 editor.read 权限，请在 Settings › Plugins › MyBatis Log 里开启".to_string(),
        ),
        other => other,
    }
}

impl MybatisLog {
    /// 读编辑器选中内容（只有光标时读整篇）→ 还原 → 打开面板。
    /// 返回是否至少还原出一条 SQL。
    fn restore_editor_selection(&mut self, ctx: &Invocation) -> Result<bool, Error> {
        let text = read_editor_text(ctx)?;
        self.set_input(&text, true, false, "编辑器选中");
        let _ = host::reveal_view(VIEW);
        Ok(!self.results.is_empty())
    }

    /// 把控制台高亮（API 1.12）和可点击链接（API 1.21）下发给宿主。
    ///
    /// 插件不读控制台内容，只给正则与颜色；宿主自己匹配。设置项关掉时下发
    /// 空列表即清除。必须在 `activate` 里就调用：插件是懒激活的，此前只在
    /// 面板 `init` 时下发，导致用户不先打开面板就永远看不到控制台里的可点行。
    fn apply_console_integrations(&self) {
        let highlight = console::apply(host::setting_bool(console::SETTING_KEY).unwrap_or(true));
        let links =
            console_link::apply(host::setting_bool(console_link::SETTING_KEY).unwrap_or(true));
        // 宿主拒绝规则时（例如正则不合法）不能悄悄吞掉，否则界面毫无反馈。
        for (what, res) in [("高亮", highlight), ("可点击链接", links)] {
            if let Err(e) = res {
                host::notify(
                    NotificationLevel::Warning,
                    "MyBatis Log",
                    &format!("控制台{what}规则未能注册：{e}"),
                );
            }
        }
    }
}

impl Plugin for MybatisLog {
    fn activate(&mut self, _ctx: &Context) -> Result<(), Error> {
        self.apply_console_integrations();
        // 订阅控制台输出（API 1.21 的 `run-output`，需要 run.output）。必须在
        // 激活时就订阅：宿主只跟踪订阅之后启动的运行。没授权时订阅失败，忽略
        // 即可——点击日志行会退回「只还原被点的那一行」。
        let _ = host::subscribe(EventKind::RunOutput);
        Ok(())
    }

    /// 缓存最近的控制台输出，供点击日志行时配对 Preparing / Parameters。
    fn handle_events(&mut self, events: &[Event], _ctx: &Invocation) {
        for ev in events {
            if let Event::Other { kind, data } = ev
                && kind == "run-output"
                && let Ok(out) = serde_json::from_str::<RunOutputEvent>(data)
                && out.stream != "system"
            {
                self.run_buffer.feed_chunk(&out.run_id, &out.text);
            }
        }
    }

    fn run_command(
        &mut self,
        id: &str,
        ctx: &Invocation,
        arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        self.ensure_loaded();
        match id {
            "restore-selection" => {
                if !self.restore_editor_selection(ctx)? {
                    return Ok(Some(
                        "没有识别到 Preparing: 日志行，面板里说明了支持的格式".to_string(),
                    ));
                }
                Ok(Some(format!("已还原 {} 条 SQL", self.results.len())))
            }
            // 编辑器右键菜单「还原并复制 SQL」：还原选中的日志，并把可执行 SQL
            // 直接放进剪贴板，省掉再去面板点一次「复制」。
            "restore-and-copy" => {
                if !self.restore_editor_selection(ctx)? {
                    return Ok(Some(
                        "没有识别到 Preparing: 日志行，面板里说明了支持的格式".to_string(),
                    ));
                }
                let sql = self.all_sql();
                host::copy_to_clipboard(&sql).map_err(|e| match e {
                    Error::Denied(_) => Error::Failed(
                        "缺少 clipboard 权限，请在 Settings › Plugins › MyBatis Log 里开启"
                            .to_string(),
                    ),
                    other => other,
                })?;
                Ok(Some(format!(
                    "已还原 {} 条 SQL，已复制到剪贴板，直接粘贴即可",
                    self.results.len()
                )))
            }
            // 控制台里点一下命中行就走这条（API 1.21）：宿主把整行文本当参数传进来。
            // 这里先剥掉时间戳 / 线程 / logger 前缀，剩下的正文才认得出来。
            "restore-console-line" => {
                let Some(raw) = arg else {
                    return Ok(None);
                };
                // 宿主传的是 JSON（{ text, line, argument }）；裸行也兼容。
                let whole = console_link::line_from_argument(raw);
                let clicked = console_link::strip_prefix(&whole).to_string();
                if clicked.is_empty() {
                    return Ok(None);
                }
                // 优先从缓存的控制台输出里把同组行拼回来（Preparing + Parameters +
                // Total），这样还原出来的就是带参数的可执行 SQL。没有 run.output
                // 权限、日志在订阅前就输出、或已滚出缓存时退回只还原被点的这一行。
                let paired = console_link::paired_block(&self.run_buffer.snapshot(), &clicked);
                let paired_hit = paired.is_some();
                let input = paired.unwrap_or_else(|| clicked.clone());
                self.set_input(&input, true, false, "控制台点击");
                let _ = host::reveal_view(VIEW);
                if self.results.is_empty() {
                    if console_link::is_parameters_line(&clicked) {
                        return Ok(Some(
                            "没在最近的控制台输出里找到这条 Parameters 对应的 Preparing 行"
                                .to_string(),
                        ));
                    }
                    // 只点到 Preparing 一行时没有参数，但 SQL 仍然能出；真出不来才提示。
                    return Ok(Some("这一行没能还原成 SQL".to_string()));
                }
                // 点击即复制：还原出的 SQL 直接进剪贴板，可以直接粘到数据库客户端。
                // 剪贴板不可用（权限被拒）时不影响还原与面板展示，只是不带这句提示。
                let copied = host::copy_to_clipboard(&self.all_sql()).is_ok();
                let suffix = if copied {
                    "，已复制到剪贴板，直接粘贴即可"
                } else {
                    ""
                };
                if !paired_hit && console_link::is_preparing_line(&clicked) {
                    return Ok(Some(format!(
                        "已还原 {} 条 SQL{suffix}（未配对到 Parameters 行，? 保持原样）",
                        self.results.len()
                    )));
                }
                Ok(Some(format!("已还原 {} 条 SQL{suffix}", self.results.len())))
            }
            "copy-all" => {
                let sql = self.all_sql();
                if sql.is_empty() {
                    return Ok(Some("还没有可复制的结果".to_string()));
                }
                host::copy_to_clipboard(&sql)?;
                Ok(Some(format!("已复制 {} 条 SQL", self.results.len())))
            }
            "clear" => {
                self.clear();
                Ok(None)
            }
            other => Err(Error::NotFound(format!("command {other}"))),
        }
    }
}

impl Views for MybatisLog {
    fn render(
        &mut self,
        _view: &str,
        _viewport: Option<Viewport>,
        _ctx: &Invocation,
    ) -> Result<View, Error> {
        // 声明了 web view，真正的界面由 web/index.html 画。
        Ok(View::message("正在加载 MyBatis Log…"))
    }

    fn handle(&mut self, _view: &str, event: ViewEvent, _ctx: &Invocation) -> Result<(), Error> {
        if let ViewEvent::Message(text) = event {
            self.on_message(&text);
        }
        Ok(())
    }
}

register_plugin!(MybatisLog, views);

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "==>  Preparing: select * from user where id = ? and name = ?\n\
                       ==> Parameters: 7(Long), 张三(String)";

    fn plugin() -> MybatisLog {
        MybatisLog {
            state: State::default(),
            loaded: true,
            ..MybatisLog::default()
        }
    }

    #[test]
    fn state_normalize_fixes_bad_saved_values() {
        let s = State {
            max_history: 999,
            options: Options {
                quote: "bogus".into(),
                null_literal: "bogus".into(),
                ..Options::default()
            },
            ..State::default()
        }
        .normalize();
        assert_eq!(s.max_history, MAX_HISTORY);
        assert_eq!(s.options.quote, "single");
        assert_eq!(s.options.null_literal, "NULL");
    }

    #[test]
    fn restoring_sets_results_and_snapshot_shape() {
        let _host = openidea_plugin::mock::MockHost::install();
        let mut p = plugin();
        p.set_input(LOG, true, false, "编辑器选中");
        assert_eq!(p.results.len(), 1);
        assert_eq!(
            p.results[0].sql,
            "select * from user where id = 7 and name = '张三'"
        );
        let snap = p.snapshot();
        assert_eq!(snap["type"], "snapshot");
        assert_eq!(snap["source"], "编辑器选中");
        assert_eq!(snap["results"].as_array().unwrap().len(), 1);
        assert_eq!(snap["history"].as_array().unwrap().len(), 1);
        assert_eq!(p.notes.len(), 0);
    }

    #[test]
    fn history_deduplicates_and_respects_limit() {
        let _host = openidea_plugin::mock::MockHost::install();
        let mut p = plugin();
        p.state.max_history = 3;
        p.set_input(LOG, true, false, "面板输入");
        p.set_input(LOG, true, false, "面板输入");
        assert_eq!(p.state.history.len(), 1);
        p.set_input("Preparing: select 1\nParameters: ", true, false, "面板输入");
        p.set_input("Preparing: select 2\nParameters: ", true, false, "面板输入");
        p.set_input("Preparing: select 3\nParameters: ", true, false, "面板输入");
        assert_eq!(p.state.history.len(), 3);
    }

    #[test]
    fn options_change_recomputes_display() {
        let _host = openidea_plugin::mock::MockHost::install();
        let mut p = plugin();
        p.set_input(LOG, false, false, "面板输入");
        assert!(p.results[0].pretty.contains('\n'));
        p.set_option("pretty", &json!(false));
        assert!(!p.results[0].pretty.contains('\n'));
        p.set_option("quote", &json!("double"));
        assert!(p.results[0].sql.contains("\"张三\""));
        p.set_option("quote", &json!("nonsense"));
        assert_eq!(p.state.options.quote, "single");
    }

    #[test]
    fn metadata_is_serialized_on_each_result() {
        let _host = openidea_plugin::mock::MockHost::install();
        let mut p = plugin();
        p.set_input(LOG, false, false, "面板输入");
        assert_eq!(p.snapshot()["display"], serde_json::Value::Null);
        assert_eq!(p.results[0].kind, "SELECT");
        assert_eq!(p.results[0].param_rows.len(), 2);
    }

    #[test]
    fn auto_history_merges_and_labels_are_readable() {
        let _host = openidea_plugin::mock::MockHost::install();
        let mut p = plugin();
        p.set_input(LOG, true, true, "面板输入");
        assert_eq!(p.state.history.len(), 1);
        assert!(p.state.history[0].label.contains("SELECT"));
        assert!(p.state.history[0].label.contains("条"));
        p.set_input(
            "Preparing: update t set a = 1\nParameters: ",
            true,
            true,
            "面板输入",
        );
        assert_eq!(p.state.history.len(), 1);
        assert!(p.state.history[0].label.contains("UPDATE"));
        p.set_input(LOG, true, false, "面板输入");
        assert_eq!(p.state.history.len(), 2);
    }

    #[test]
    fn legacy_state_json_without_auto_field_still_loads() {
        let state: State = serde_json::from_str(
            r#"{"input":"x","history":[{"label":"a","text":"b"}],"maxHistory":5}"#,
        )
        .unwrap();
        assert_eq!(state.history.len(), 1);
        assert!(!state.history[0].auto);
        assert!(state.show_status);
    }

    #[test]
    fn history_load_and_delete_roundtrip() {
        let _host = openidea_plugin::mock::MockHost::install();
        let mut p = plugin();
        p.set_input(LOG, true, false, "面板输入");
        p.on_message(&json!({ "type": "restore", "text": "Preparing: select 9\nParameters: ", "remember": true }).to_string());
        assert_eq!(p.state.history.len(), 2);
        p.on_message(&json!({ "type": "history", "index": 1 }).to_string());
        assert_eq!(p.source, "历史记录");
        assert_eq!(p.state.input, LOG);
        p.on_message(&json!({ "type": "deleteHistory", "index": 0 }).to_string());
        assert_eq!(p.state.history.len(), 1);
    }

    #[test]
    fn clear_empties_results_but_keeps_history() {
        let _host = openidea_plugin::mock::MockHost::install();
        let mut p = plugin();
        p.set_input(LOG, true, false, "面板输入");
        p.clear();
        assert!(p.results.is_empty());
        assert_eq!(p.state.input, "");
        assert_eq!(p.state.history.len(), 1);
    }

    #[test]
    fn view_messages_are_routed() {
        let _host = openidea_plugin::mock::MockHost::install();
        let mut p = plugin();
        p.on_message(&json!({ "type": "init" }).to_string());
        p.on_message(&json!({ "type": "restore", "text": LOG, "remember": true }).to_string());
        assert_eq!(p.results.len(), 1);
        p.on_message(&json!({ "type": "history", "index": 0 }).to_string());
        assert_eq!(p.source, "历史记录");
        p.on_message(&json!({ "type": "deleteHistory", "index": 0 }).to_string());
        assert!(p.state.history.is_empty());
        p.on_message(&json!({ "type": "clear" }).to_string());
        assert!(p.results.is_empty());
        p.on_message("not json");
        p.on_message(&json!({ "type": "unknown" }).to_string());
    }

    #[test]
    fn restore_and_copy_puts_the_sql_on_the_clipboard() {
        let host = openidea_plugin::mock::MockHost::install();
        let mut p = plugin();
        let text = "==>  Preparing: select * from user where id = ? and name = ?\n\
                    ==> Parameters: 7(Long), 张三(String)";
        let second_len = text
            .lines()
            .nth(1)
            .unwrap()
            .chars()
            .map(|c| c.len_utf16() as u32)
            .sum::<u32>();
        host.open_editor("app.log", "log", text, &[(0, 0, 1, second_len)]);
        let out = p
            .run_command("restore-and-copy", &host.invocation(), None)
            .unwrap()
            .unwrap();
        assert!(out.contains("已复制到剪贴板"), "{out}");
        let clip = host.clipboard().unwrap();
        assert!(
            clip.contains("select * from user where id = 7 and name = '张三'"),
            "剪贴板里应是回填后的 SQL：{clip}"
        );
        assert!(clip.trim_end().ends_with(';'), "带分号方便直接粘贴：{clip}");
        assert_eq!(p.results.len(), 1);
        assert_eq!(p.source, "编辑器选中");
        assert_eq!(host.revealed_views(), vec![VIEW.to_string()]);
    }

    #[test]
    fn restore_and_copy_copies_every_statement_and_reports_nothing_recognised() {
        let host = openidea_plugin::mock::MockHost::install();
        let mut p = plugin();
        let text = "==>  Preparing: select * from a where id = ?\n\
                    ==> Parameters: 1(Long)\n\
                    ==>  Preparing: update b set x = ? where id = ?\n\
                    ==> Parameters: v(String), 2(Long)";
        let last_len = text
            .lines()
            .last()
            .unwrap()
            .chars()
            .map(|c| c.len_utf16() as u32)
            .sum::<u32>();
        host.open_editor("app.log", "log", text, &[(0, 0, 3, last_len)]);
        let out = p
            .run_command("restore-and-copy", &host.invocation(), None)
            .unwrap()
            .unwrap();
        assert!(out.contains("已还原 2 条 SQL"), "{out}");
        let clip = host.clipboard().unwrap();
        assert_eq!(
            clip,
            "select * from a where id = 1;\nupdate b set x = 'v' where id = 2;"
        );

        // 选中的不是日志：不覆盖剪贴板，提示支持的格式
        let host2 = openidea_plugin::mock::MockHost::install();
        let mut p2 = plugin();
        host2.open_editor("app.log", "log", "just some text", &[(0, 0, 0, 14)]);
        let out = p2
            .run_command("restore-and-copy", &host2.invocation(), None)
            .unwrap()
            .unwrap();
        assert!(out.contains("没有识别到 Preparing"), "{out}");
        assert!(host2.clipboard().is_none(), "没还原出东西就不该动剪贴板");
    }

    #[test]
    fn a_console_click_restores_after_stripping_the_log_prefix() {
        let host = openidea_plugin::mock::MockHost::install();
        let mut p = plugin();
        let ctx = host.invocation();
        // 裸行（老宿主或单测）也兼容。
        let line = "2026-11-13 10:00:00.123 DEBUG 1 --- [main] c.e.mapper.UserMapper.selectById : ==>  Preparing: select * from user where id = ? and name = ?";
        let out = p
            .run_command("restore-console-line", &ctx, Some(line))
            .unwrap();
        assert!(out.unwrap().contains("已还原 1 条 SQL"));
        assert_eq!(p.source, "控制台点击");
        assert_eq!(p.results.len(), 1);
        assert!(p.results[0].sql.contains("select * from user"));
        // 只点到 Preparing 一行时没有 Parameters，占位符原样留着，并给出提示。
        assert!(p.results[0].sql.contains('?'), "缺参数行时占位符应保留");
        assert!(
            p.results[0]
                .warnings
                .iter()
                .any(|w| w.contains("Parameters"))
        );
        assert_eq!(host.revealed_views(), vec![VIEW.to_string()]);
        assert_eq!(
            host.clipboard().as_deref(),
            Some(format!("{};", p.results[0].sql).as_str()),
            "点击控制台日志行后，还原出的 SQL（带分号）应直接进剪贴板"
        );
    }

    #[test]
    fn a_console_click_with_the_hosts_json_argument_uses_the_whole_line() {
        let host = openidea_plugin::mock::MockHost::install();
        let mut p = plugin();
        // 宿主 API 1.21 实际传的 JSON：text 只是匹配到的一小截。
        let arg = json!({
            "text": "Preparing: s",
            "line": "2026-12-17 15:50:50.180 DEBUG 49752 INSURANCE-FILEHANDING [N/A] [scheduling-1] com.fingard.insurance.filehanding.dao.keeprecord.ArchiveRelationTaskMapper.selectPendingForUpdate -==>  Preparing: select * from t_archive_relation_task where consumetype = ? order by createdon asc limit ? for update skip locked",
            "argument": null
        })
        .to_string();
        let out = p
            .run_command("restore-console-line", &host.invocation(), Some(&arg))
            .unwrap();
        assert!(
            out.unwrap().contains("已还原 1 条 SQL"),
            "应能还原整行而不是片段"
        );
        assert_eq!(p.results.len(), 1);
        let sql = &p.results[0].sql;
        assert!(
            sql.contains("from t_archive_relation_task"),
            "拿到的是整条 SQL：{sql}"
        );
        assert!(
            sql.contains("for update skip locked"),
            "不能被 JSON 尾巴污染：{sql}"
        );
        assert!(
            !sql.contains("\"argument\""),
            "不能把宿主传入的 JSON 当 SQL：{sql}"
        );
        assert_eq!(host.revealed_views(), vec![VIEW.to_string()]);
    }

    #[test]
    fn activation_registers_console_rules_without_opening_the_panel() {
        use openidea_plugin::Plugin;
        let host = openidea_plugin::mock::MockHost::install();
        host.on_own_command("restore-console-line", |_| Ok(None));
        let mut p = plugin();
        // 只激活、不发面板 init：控制台规则与链接都要已经下发。
        p.activate(&Default::default()).unwrap();
        assert!(
            !host.console_links().is_empty(),
            "激活时就该下发控制台链接规则"
        );
        assert!(
            !host.console_rules().is_empty(),
            "激活时就该下发控制台高亮规则"
        );
    }

    /// 模拟宿主推来一块控制台输出（API 1.21 的 run-output 事件）。
    fn feed_output(p: &mut MybatisLog, host: &openidea_plugin::mock::MockHost, text: &str) {
        let data = json!({
            "runId": "run-1",
            "configId": "Spring Boot",
            "stream": "stdout",
            "text": text,
        })
        .to_string();
        p.handle_events(
            &[Event::Other {
                kind: "run-output".to_string(),
                data,
            }],
            &host.invocation(),
        );
    }

    const PREPARING_LINE: &str = "2026-12-17 16:00:10.439 DEBUG 49752 INSURANCE-FILEHANDING [N/A] [scheduling-1] com.fingard.insurance.filehanding.dao.keeprecord.ArchiveRelationTaskMapper.selectPendingForUpdate -==>  Preparing: select * from t_archive_relation_task where consumetype = ? order by createdon asc limit ? for update skip locked";
    const PARAMETERS_LINE: &str = "2026-12-17 16:00:10.440 DEBUG 49752 INSURANCE-FILEHANDING [N/A] [scheduling-1] com.fingard.insurance.filehanding.dao.keeprecord.ArchiveRelationTaskMapper.selectPendingForUpdate -==> Parameters: 1(String), 100(Integer)";
    const TOTAL_LINE: &str = "2026-12-17 16:00:10.440 DEBUG 49752 INSURANCE-FILEHANDING [N/A] [scheduling-1] com.fingard.insurance.filehanding.dao.keeprecord.ArchiveRelationTaskMapper.selectPendingForUpdate -<==      Total: 3";

    fn click_json(line: &str) -> String {
        json!({ "text": "Preparing: s", "line": line, "argument": null }).to_string()
    }

    #[test]
    fn console_click_pairs_following_parameters_from_run_output() {
        let host = openidea_plugin::mock::MockHost::install();
        let mut p = plugin();
        p.activate(&Default::default()).unwrap();
        feed_output(
            &mut p,
            &host,
            &format!("{PREPARING_LINE}\n{PARAMETERS_LINE}\n{TOTAL_LINE}\n"),
        );

        let out = p
            .run_command(
                "restore-console-line",
                &host.invocation(),
                Some(&click_json(PREPARING_LINE)),
            )
            .unwrap()
            .unwrap();
        assert!(out.contains("已还原 1 条 SQL"), "{out}");
        assert_eq!(p.results.len(), 1);
        // 参数应已回填：String 加引号、Integer 原样
        assert_eq!(
            p.results[0].sql,
            "select * from t_archive_relation_task where consumetype = '1' order by createdon asc limit 100 for update skip locked"
        );
        assert_eq!(p.results[0].rows, Some(3), "Total 行也应被带进来");
        assert!(
            p.results[0].warnings.is_empty(),
            "{:?}",
            p.results[0].warnings
        );
        // 输入框里是合并后的整组日志（不带时间戳前缀）
        assert!(
            p.state.input.contains("==>  Preparing:")
                && p.state
                    .input
                    .contains("==> Parameters: 1(String), 100(Integer)")
                && p.state.input.contains("Total: 3"),
            "{}",
            p.state.input
        );
        assert_eq!(host.revealed_views(), vec![VIEW.to_string()]);
    }

    #[test]
    fn run_output_chunks_split_mid_line_still_pair() {
        let host = openidea_plugin::mock::MockHost::install();
        let mut p = plugin();
        let whole = format!("{PREPARING_LINE}\n{PARAMETERS_LINE}\n");
        // 块边界切在 Preparing 行中间
        let cut = 40;
        feed_output(&mut p, &host, &whole[..cut]);
        feed_output(&mut p, &host, &whole[cut..]);
        let out = p
            .run_command(
                "restore-console-line",
                &host.invocation(),
                Some(&click_json(PREPARING_LINE)),
            )
            .unwrap()
            .unwrap();
        assert!(out.contains("已还原 1 条 SQL"), "{out}");
        assert_eq!(
            p.results[0].sql,
            "select * from t_archive_relation_task where consumetype = '1' order by createdon asc limit 100 for update skip locked"
        );
    }

    #[test]
    fn clicking_a_parameters_line_pairs_with_the_preparing_above_it() {
        let host = openidea_plugin::mock::MockHost::install();
        let mut p = plugin();
        // 中间夹一行无关日志，也不影响配对 Parameters 与上面的 Preparing。
        feed_output(
            &mut p,
            &host,
            &format!("{PREPARING_LINE}\n{PARAMETERS_LINE}\n{TOTAL_LINE}\n"),
        );
        let out = p
            .run_command(
                "restore-console-line",
                &host.invocation(),
                Some(&click_json(PARAMETERS_LINE)),
            )
            .unwrap()
            .unwrap();
        assert!(out.contains("已还原 1 条 SQL"), "{out}");
        assert_eq!(
            p.results[0].sql,
            "select * from t_archive_relation_task where consumetype = '1' order by createdon asc limit 100 for update skip locked"
        );
        assert_eq!(host.revealed_views(), vec![VIEW.to_string()]);
    }

    #[test]
    fn batched_parameters_in_run_output_expand_into_several_statements() {
        let host = openidea_plugin::mock::MockHost::install();
        let mut p = plugin();
        let preparing =
            "2026-12-17 16:00:19.513 DEBUG 49752 X -==>  Preparing: insert into log (a) values (?)";
        let p1 = "2026-12-17 16:00:19.514 DEBUG 49752 X -==> Parameters: 1(Integer)";
        let p2 = "2026-12-17 16:00:19.515 DEBUG 49752 X -==> Parameters: 2(Integer)";
        let total = "2026-12-17 16:00:19.516 DEBUG 49752 X -<==    Updates: 2";
        feed_output(
            &mut p,
            &host,
            &format!("{preparing}\n{p1}\n{p2}\n{total}\n"),
        );
        let out = p
            .run_command(
                "restore-console-line",
                &host.invocation(),
                Some(&click_json(preparing)),
            )
            .unwrap()
            .unwrap();
        assert!(out.contains("已还原 2 条 SQL"), "{out}");
        assert_eq!(p.results.len(), 2);
        assert_eq!(p.results[0].sql, "insert into log (a) values (1)");
        assert_eq!(p.results[1].sql, "insert into log (a) values (2)");
    }

    #[test]
    fn repeated_statement_pairs_with_the_latest_occurrence() {
        let host = openidea_plugin::mock::MockHost::install();
        let mut p = plugin();
        let preparing = "DEBUG X -==>  Preparing: select * from t where id = ?";
        let p_old = "DEBUG X -==> Parameters: 1(Integer)";
        let p_new = "DEBUG X -==> Parameters: 2(Integer)";
        feed_output(
            &mut p,
            &host,
            &format!("{preparing}\n{p_old}\n{preparing}\n{p_new}\n"),
        );
        p.run_command(
            "restore-console-line",
            &host.invocation(),
            Some(&click_json(preparing)),
        )
        .unwrap();
        assert_eq!(p.results[0].sql, "select * from t where id = 2");
    }

    #[test]
    fn system_stream_lines_are_not_buffered() {
        let host = openidea_plugin::mock::MockHost::install();
        let mut p = plugin();
        let data = json!({
            "runId": "run-1",
            "configId": "Spring Boot",
            "stream": "system",
            "text": format!("{PREPARING_LINE}\n{PARAMETERS_LINE}\n"),
        })
        .to_string();
        p.handle_events(
            &[Event::Other {
                kind: "run-output".to_string(),
                data,
            }],
            &host.invocation(),
        );
        assert!(p.run_buffer.snapshot().is_empty());
    }

    #[test]
    fn clicking_a_parameters_line_restores_nothing_on_its_own() {
        // 没有缓存到对应的控制台输出（未授权 run.output 或旧日志）：参数行
        // 没有语句可附着，还原是空的，给出明确提示。
        let host = openidea_plugin::mock::MockHost::install();
        let mut p = plugin();
        let line = "2026-11-13 10:00:00.130 DEBUG 1 --- [main] c.e.mapper.UserMapper.selectById : ==> Parameters: 7(Long), 张三(String)";
        let out = p
            .run_command("restore-console-line", &host.invocation(), Some(line))
            .unwrap();
        assert!(
            out.unwrap()
                .contains("找到这条 Parameters 对应的 Preparing 行"),
            "应提示没找到对应的 Preparing 行"
        );
        assert!(p.results.is_empty());
    }

    #[test]
    fn activate_survives_without_run_output_grant_and_falls_back_to_single_line() {
        use openidea_plugin::Plugin;
        let host = openidea_plugin::mock::MockHost::install()
            .with_capabilities(&["editor.read", "storage"]);
        let mut p = plugin();
        // 没授权 run.output：订阅失败被忽略，激活照常成功
        p.activate(&Default::default()).unwrap();
        let out = p
            .run_command(
                "restore-console-line",
                &host.invocation(),
                Some(&click_json(PREPARING_LINE)),
            )
            .unwrap()
            .unwrap();
        assert!(out.contains("未配对到 Parameters 行"), "{out}");
        assert_eq!(p.results.len(), 1);
        assert!(p.results[0].sql.contains("consumetype = ?"));
    }

    #[test]
    fn a_console_click_without_an_argument_does_nothing() {
        let host = openidea_plugin::mock::MockHost::install();
        let mut p = plugin();
        assert!(
            p.run_command("restore-console-line", &host.invocation(), None)
                .unwrap()
                .is_none()
        );
        assert!(p.results.is_empty());
    }

    #[test]
    fn copy_all_needs_clipboard_and_joins_the_results() {
        let host = openidea_plugin::mock::MockHost::install().with_capabilities(&[
            "editor.read",
            "storage",
            "clipboard",
        ]);
        let mut p = plugin();
        let ctx = host.invocation();
        p.set_input(LOG, false, false, "测试");
        let out = p.run_command("copy-all", &ctx, None).unwrap().unwrap();
        assert!(out.contains("已复制 1 条"));
        let clip = host.clipboard().unwrap();
        assert!(clip.contains("select * from user"));
        assert!(
            clip.trim_end().ends_with(';'),
            "复制出的 SQL 应带分号，方便直接执行"
        );
    }

    #[test]
    fn copy_all_reports_an_empty_result_set() {
        let host = openidea_plugin::mock::MockHost::install().with_capabilities(&[
            "editor.read",
            "storage",
            "clipboard",
        ]);
        let mut p = plugin();
        let out = p
            .run_command("copy-all", &host.invocation(), None)
            .unwrap()
            .unwrap();
        assert!(out.contains("还没有可复制的结果"));
    }

}
