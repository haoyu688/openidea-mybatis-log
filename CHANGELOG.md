# Changelog

## 0.4.0

日志行本身就是入口。

- **控制台日志行可点击**（`ui.set-console-links`，API 1.21）：Run / Debug 控制台里那条 `Preparing:` 现在带可点击区域，**点一下就把这条 SQL 还原进面板并弹出来**。此前得先选中一段日志、切到面板、再粘进去——三步变一步。日志行前面的时间戳 / 线程 / logger 前缀会先剥掉，只保留 `==> Preparing: ...`。
- 只给 `Preparing` 行挂链接。单点一行 `Parameters` 没有语句可附着，还原出来必然是空的，挂了反而误导用户。
- **还原后的通知带按钮**（`notify_with_actions`）：选中多条批量还原、或点控制台还原之后，弹一条通知，上面直接有「复制」「打开面板」。整天关着面板写代码的人不用再去面板里翻。设置项 `notifyAfterRestore`，**默认关**——不想被通知打断的人不该被迫改设置。
- 新增命令 `restore-console-line`、`copy-all`；新增设置项 `consoleLinks`（默认开）、`notifyAfterRestore`（默认关）。
- 升级 `engines.openidea` 到 `^1.21`；仍然不读取控制台文本，权限不变（`editor.read` + `storage` + `clipboard`）。单测 40 → 54。

## 0.3.0

日志还没进面板，先在控制台里看得懂。

- **SDK 升级到 Plugin API 1.21**，最低要求 OpenIDEA 0.1.49（`engines.openidea = "^1.12"`，取 1.12 是因为用到了控制台高亮规则）。
- **控制台高亮规则**（`ui.set-console-rules`，API 1.12）：在 Run / Debug 控制台里，`Preparing`（蓝、加粗）、`Parameters`（青）、`Total` / `Updates`（绿）整行着色；`SELECT / INSERT / UPDATE / DELETE / WITH` 洋红加粗，`FROM / JOIN / WHERE / ORDER BY` 等子句蓝，字符串参数绿；`SQLSyntaxErrorException`、连接池耗尽、死锁等异常整行红加粗。
- **没有新增任何权限**：插件把正则和颜色交给 IDE，由 IDE 自己匹配控制台输出，插件始终拿不到日志文本，仍然是 `editor.read` + `storage`。
- 新增设置项 `consoleHighlight`（默认开）；关掉时下发空规则列表，等于清除，不会残留上一版的配色。
- 规则顺序即优先级：整行级规则在前、关键字规则在后，避免正常语句被涂成一片。
- 新增测试 3 项（37 → 40），覆盖规则非空且启用、整行规则优先、设置键与 schema 一致。

## 0.2.1 — 历史记录修好

- **问题**：粘贴触发的自动还原走 `remember:false`，历史下拉框长期为空；且历史标签取日志第一行前 56 字符，带时间戳的日志看起来全是同一串前缀。
- 停止输入约 1.2 秒后自动保存一条历史；连续修改由 host 合并为同一条（`HistoryItem.auto`），不会刷屏。点「还原 SQL」或 `Ctrl/⌘+Enter` 仍立即另存一条。
- 历史标签改为 `SQL 类型 · 条数 · SQL 开头`（例如 `SELECT · 6 条 · select id, name...`），一眼可分辨。
- 历史区补上提示文案；旧存储里没有 `auto` 字段的历史条目仍可正常读取（serde default）。
- 新增 3 组测试：自动历史合并与标签、旧 JSON 兼容、载入/删除往返。单元测试 34 → 37 个。
- 能力不变，仍只申请 `editor.read` + `storage` 两个 Low。

## 0.2.0 — 零新能力增强

- 每条 SQL 增加类型徽章、logger 名、耗时（`Time: 12 ms` / `(123 ms)`）与 `Total:` / `Updates:` 行数，卡片按 logger 着色分组。
- 参数对照表：序号、原始值、Java 类型、回填后的值；可在设置或面板里切回紧凑参数标签。
- 面板支持按 SQL 类型、关键字筛选和「只看风险」；静态风险提示覆盖无 `WHERE` 的 UPDATE/DELETE、TRUNCATE/DROP/ALTER、无过滤的 `SELECT *`。
- SQL 语法高亮支持行注释与块注释；关键字表保持不变。
- 新增日志方言：Hibernate `binding parameter`、P6Spy `|statement|` / `|parameters|`、log4j2 JSON 布局的 `message` 字段。
- 设置新增 `showParamTable` 与 `riskHints`（默认开启），状态仍保存在本机。
- **能力不变**：仍只申请 `editor.read` + `storage` 两个 Low，安装与升级都不需要重新授权。
- 单元测试 27 → 33 个（新增元数据、方言、风险、显示开关 6 组），clippy `-D warnings` 零告警。

## 0.1.0 — 首个版本

- 还原 MyBatis / MyBatis-Plus 的 `Preparing:` + `Parameters:` 日志：按 `?` 顺序回填，支持带时间戳 / logger 名的前缀与一次多条 SQL。
- 按 Java 类型渲染参数：数值与布尔原样，字符串 / 日期 / 枚举加引号并转义，`null`、空串、带包名类型、值内含逗号都做了处理。
- 只替换引号与注释之外的 `?`；占位符与参数数量不符时保留 `?` 并给出提示。
- 展示选项：子句换行美化、关键字大写、末尾分号、单双引号、`NULL`/`null` 写法；复制出去的始终是单行可执行 SQL。
- 三种输入：面板粘贴自动还原、`Alt+Shift+M`（macOS `⌘⇧M`）还原编辑器选中文本、命令面板命令；只有光标时读整篇文档。
- 单条 / 全部复制、历史记录载入与删除、状态栏条数、右侧沙箱面板（明暗主题适配）。
- 能力只有 `editor.read` + `storage` 两个 Low；不联网、不执行程序、不读写项目文件与系统剪贴板。
- 27 个单元测试（`src/restore.rs` 22 个、`src/lib.rs` 5 个），clippy `-D warnings` 零告警。
