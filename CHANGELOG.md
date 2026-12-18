# Changelog

## 0.4.1

控制台点击与高亮修好，点击可自动配对参数，支持多框架日志，支持右键还原并复制。

- **右键还原并复制（`editor.context` 菜单）**：编辑器里选中 MyBatis 日志 → 右键 → `MyBatis Log: 还原并复制 SQL`，还原完成自动把可执行的单行 SQL 放进剪贴板（多条以 `;` 结尾逐行排列），直接粘贴使用；同时打开面板展示结果。没有识别到日志行时不覆盖剪贴板并提示。
- **点击自动配对参数并复制（`run.output`，API 1.21）**：授权后在内存里保留最近的控制台输出（最多 3000 行 / 1 MiB，不写盘、不上传）；点 `Preparing:` 或 `Parameters:` 行时把同组的 `Preparing` + 紧随的 `Parameters`（批量多行）+ `<== Total:` / `<== Updates:` 拼回来，直接还原成带参数的可执行 SQL、**自动复制到剪贴板**并打开面板，不再只剩一堆 `?`，也省掉去面板再点「复制」。未授权 / 订阅前的旧输出 / 已滚出缓存时退回只还原被点的这一行并提示。
- `Parameters:` 行也可点击；点它往前找最近的 `Preparing:`（不跨过上一组的 `Total`）；同一条语句重复出现取最新一次。
- 新增 `run.output`（Medium）能力及说明；`capabilities.reasons` 同步补齐。

- **根因：链接规则里的内联标志被宿主拒绝**。宿主用 JavaScript 正则，明确不支持 `(?i)`；0.4.0 的链接规则带了 `(?i)`，`set_console_links` 直接以 `invalid` 失败，而调用处 `let _ =` 把错误吞了——所以无论开不开面板，控制台里都既没有可点区域也没有高亮。现在改用 `ignore_case` 字段，规则下发失败也会弹通知而不是静默。

- **修复：插件不激活**。控制台高亮与可点击链接此前只在面板 `init` 时下发，而插件是懒激活的——不先打开 MyBatis Log 面板，规则永远不会注册，控制台里既没有下划线也点不动。现在在 `activate` 里就下发规则，`activation` 增加 `on-startup-finished`，装完直接跑应用就能点。
- **修复：点击参数解析错**（`restore-console-line`）。宿主（API 1.21）传给命令的是 JSON：`{ "text": 正则匹配片段, "line": 整行, "argument": ... }`，此前把整段 JSON 当日志行去剥前缀，还原结果不对。现在优先取 `line` 字段的整行，裸行输入也继续兼容。
- **修复：带时间戳的日志行匹配不上高亮**。整行级规则原先用 `^` 锚定行首，标准 logback / p6spy 前缀（`2026-... DEBUG ... logger -==> Preparing: ...`）一条都命中不了；改为不锚定行首的写法，标准日志也能整行着色。
- 链接规则合并成一条不锚定行首的 `\bpreparing:\s*\S`（`ignore_case = true`），覆盖所有日志前缀写法；高亮规则同样去掉内联标志、不锚定行首。
- 设置项说明改为「Preparing / Parameters 行可点击还原」；链接高亮从 `Preparing:` 到行尾整段 SQL，可点区域更明显。
- **多格式适配**：
  - MyBatis：批量执行（一个 `Preparing` 后多行 `Parameters`）逐组展开；兼容 `[MyBatis] Preparing:`、无 `==>`、`- ==>` / `-==>`、ANSI 彩色转义、log4j2 JSON（含转义字符）；参数值里的逗号 / 括号 / JSON 正常拆分；`null(String)` 不再误判成 NULL；`<== Row:` 不再覆盖 `<== Total:` 行数；Timestamp 末尾 `.0` 去掉
  - Hibernate：支持 `org.hibernate.SQL` / `o.h.SQL` logger 行、`format_sql=true` 的多行缩进 SQL、6.3+ 的 `(1:TYPE) <- [value]` 绑定、无序号 `as [TYPE] - [value]`、旧版 `binding 'v' to parameter: n`；类型为 VARCHAR 时像数字的值也会加引号
  - ShardingSphere：`Actual SQL: ds ::: SQL ::: [params]`
  - p6spy：默认单行格式、MyBatis-Plus `Consume Time / Execute SQL`、自定义 `sql：` / `语句:` 行
  - log4jdbc、jOOQ、EclipseLink（含 `[EL Fine]: sql:`）、Spring JdbcTemplate
- **精简与整理**：移除 0.4.0 的「还原后通知」（面板已打开，通知多余）；去掉「参数表」「风险提示」两个开关，参数对照表与风险提示常显；还原选项统一在面板工具栏调整，设置面板只留控制台高亮 / 可点击链接 / 状态栏 / 历史条数（消除两处开关各改各的）；控制台高亮规则精简为按行分类（Preparing / Parameters / Total / 异常）+ DML 与子句关键字，不再给每个单词分色；`restore.rs` 按职责拆成 `restore/{mod,parse,params,format,text}.rs`，重复的类型判断合并。
- 单测 54 → 93。

## 0.4.0

日志行本身就是入口。

- **控制台日志行可点击**（`ui.set-console-links`，API 1.21）：Run / Debug 控制台里那条 `Preparing:` 现在带可点击区域，**点一下就把这条 SQL 还原进面板并弹出来**。此前得先选中一段日志、切到面板、再粘进去——三步变一步。日志行前面的时间戳 / 线程 / logger 前缀会先剥掉，只保留 `==> Preparing: ...`。
- 只给 `Preparing` 行挂链接。单点一行 `Parameters` 没有语句可附着，还原出来必然是空的，挂了反而误导用户。
- **还原后的通知带按钮**（`notify_with_actions`）：选中多条批量还原、或点控制台还原之后，弹一条通知，上面直接有「复制」「打开面板」。设置项 `notifyAfterRestore`，**默认关**（0.4.1 已移除：面板本来就会打开，通知多余）。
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
