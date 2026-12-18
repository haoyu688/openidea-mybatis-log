# MyBatis Log

把 MyBatis / MyBatis-Plus 控制台日志里的 `Preparing:` + `Parameters:` 还原成可以直接执行的 SQL，结果一键复制或整体复制。纯本机文本处理，不联网、不执行程序、不改动项目文件。

> **定位**：只做「日志 → SQL」这一件事。Mapper 接口与 XML 之间的跳转请用官方示例插件 `openidea.mybatis`（MyBatis Navigator，0.4.1 已含 gutter 图标与 Ctrl+B）；本插件不重复导航，官方示例和社区市场里也都没有 SQL 日志还原类插件。

> **状态**：已上架 OpenIDEA 社区插件市场，插件 id `jiusi.mybatis-log`，当前 **0.4.1**，许可 Apache-2.0，插件 API `^1.21`。

## 概览 · Overview

**中文** — 把 MyBatis / MyBatis-Plus / Hibernate 日志里的 Preparing + Parameters 还原成可以直接执行的 SQL。`?` 按类型替换，批量一次还原多条，参数个数不符、SQL 被截断会直接提示，附耗时与影响行数。0.3.0 起控制台本身也按 SQL 语法上色；0.4.0 起**那行 `Preparing:` 直接可点**——0.4.1 起点击会自动把相邻的 `Parameters:` 行合并进来，参数直接回填成可执行 SQL 并弹到面板，不用先选中再切面板。只读编辑器文本与（授权后）最近的控制台输出，本机计算。

**English** — Turns MyBatis / MyBatis-Plus / Hibernate `Preparing` and `Parameters` lines back into runnable SQL. `?` placeholders get typed substitution, whole runs restore in one pass, and mismatched parameter counts or truncated statements are flagged with execution time and affected rows attached. Since 0.3.0 the console itself is syntax-highlighted too; since 0.4.0 each `Preparing:` line is **clickable** — and since 0.4.1 a click merges the adjacent `Parameters:` line in, fills the parameters and opens the panel with a runnable statement, no selecting and switching panels first. Reads editor text and (with the grant) recent console output only, computes locally.

| | |
| --- | --- |
| 输入 / Input | 日志文本（编辑器选中或粘贴） |
| 还原 / Restore | 类型化参数回填 · 批量 |
| 控制台 / Console | SQL 语法着色 · Preparing / Parameters 可点并自动配对参数（API 1.12 / 1.21） |
| 权限 / Permissions | `editor.read` + `storage`（Low）+ `clipboard` + `run.output`（Medium） |
| 明确不做 / Not doing | 不执行 SQL、不写/改控制台内容、不读项目文件 / no SQL execution, no console writes, no project file access |

## 安装

- **市场安装**：`Settings › Plugins › Available` 搜索「MyBatis Log」。
- **本地 0.4.1 验收**：`Settings › Plugins › Install from Disk`，选 `dist/jiusi.mybatis-log-0.4.1.oiplugin`；或用 `openidea-plugin link` 直接加载本目录。
- 0.4.1 新增 `run.output`（Medium，受信任项目）用于自动配对参数：升级时会弹一次授权，允许后点击日志行才带参数；不允许也能正常用，只是退回「只还原被点的那一行」。
- 装完重启 OpenIDEA；之后在右侧工具窗口打开「MyBatis Log」即可。

## 还原效果

粘贴或从编辑器里选中这样的日志：

```text
==>  Preparing: select id, name, status from user where id = ? and status = ?
==> Parameters: 1001(Long), ACTIVE(String)
<==      Total: 1
```

得到：

```sql
select id, name, status from user where id = 1001 and status = 'ACTIVE'
```

## 功能

- **三种输入**：右侧面板粘贴（自动还原）、选中日志后按 `Alt+Shift+M`（macOS `⌘⇧M`）、命令面板 `MyBatis Log: 还原选中的日志`。有选中就读选中文本，只有光标时读整篇文档（常见于直接打开 `.log` 文件）。
- **右键还原并复制（0.4.1）**：编辑器里选中日志 → 右键 → **MyBatis Log: 还原并复制 SQL**，还原完自动把带参数的可执行 SQL 放进剪贴板（多条以 `;` 结尾逐行排列），直接 `Ctrl+V` 到数据库客户端或控制台；同时打开面板展示结果。没识别到日志行时不动剪贴板并给出提示。
- **批量**：一次可处理多组 `Preparing` / `Parameters`；批量执行时同一 `Preparing` 后跟多组 `Parameters` 会逐组展开成多条 SQL；最多 300 条、输入上限 512 KiB。
- **多框架日志**（0.4.1）：
  - **MyBatis / MyBatis-Plus**：`==>  Preparing:`、`==> Preparing:`、`[MyBatis] Preparing:`、无 `==>`、带时间戳/线程/logger（`- ==> ` 与 `-==>` 都认）、ANSI 彩色转义、log4j2 JSON 布局
  - **Hibernate 5/6/7**：`Hibernate: ...`（含 `format_sql=true` 的缩进多行 SQL）、`org.hibernate.SQL` / `o.h.SQL` logger 行、`binding parameter [1] as [TYPE] - [v]`、`binding parameter as [TYPE] - [v]`、6.3+ 的 `binding parameter (1:TYPE) <- [v]`、旧版 `binding 'v' to parameter: n`
  - **ShardingSphere**：`Actual SQL: ds ::: SQL ::: [params]`（`Logic SQL` 不重复收）
  - **p6spy**：默认 `时间|耗时|statement|...|预编译SQL|带实参SQL`、MyBatis-Plus `Consume Time:.. / Execute SQL:..`、旧式 `|statement|` / `|parameters|`、自定义 `SQL耗时 / sql：`、`语句:` 输出
  - **log4jdbc**：`jdbc.sqlonly - ...`、`jdbc.sqltiming - ... {executed in N msec}`
  - **jOOQ**：`Executing query : ...` 与 `-> with bind values : ...`（优先取带实参的那行）
  - **EclipseLink**：`eclipselink.sql - ...`、`[EL Fine]: sql: ...`，以及 `bind => [..]`
  - **Spring JdbcTemplate**：`Executing prepared SQL statement [..]` / `Executing SQL query [..]` + `Setting SQL statement parameter value: ...`
  - 参数值里的逗号、括号、JSON、`null` vs `null(String)`、Timestamp 末尾 `.0` 都已处理
- **按类型渲染**：数值与布尔原样，`String` / `Date` / `Timestamp` / 枚举 / `Object` 自动加引号并转义内部引号，`null` 按可配置写法输出。
- **安全回填**：只替换引号、注释之外的 `?`；占位符与参数数量不符时保留未匹配的 `?` 并在卡片上给出提示。
- **展示选项**：子句换行美化、关键字大写、末尾分号、单/双引号、`NULL`/`null` 写法。美化只影响展示，复制出去的始终是单行可执行 SQL。
- **复制与历史**：单条复制 / 复制全部（跟随当前筛选）、停止输入自动记历史且连续修改合并为一条、标签可读、可载入与删除（最多 30 条），状态栏显示最近一次还原的条数。
- **0.2.0 · 元数据**：每条 SQL 带类型徽章、logger 名（按 logger 着色分组）、耗时与 `Total:` / `Updates:` 影响行数；兼容 Hibernate `binding parameter`、P6Spy、log4j2 JSON 布局。
- **0.2.0 · 参数对照表**：序号 / 原始值 / Java 类型 / 回填结果，始终随结果卡片展示。
- **0.2.0 · 筛选与风险**：按 SQL 类型、关键字筛选，「只看风险」；静态提示无 `WHERE` 的 UPDATE/DELETE、TRUNCATE/DROP/ALTER、无过滤的 `SELECT *`。
- **0.2.0 · 语法高亮**：关键字、字符串、数字，以及 `--` / `/* */` 注释。
- **0.3.0 · 控制台高亮**（API 1.12）：Run / Debug 控制台里 `Preparing`（蓝）、`Parameters`（青）、`Total` / `Updates`（绿）、SQL 异常（红）按行分类着色，再给 DML 与子句关键字分色。插件只把正则和颜色交给 IDE，**不读取控制台内容**，也没有新增权限；设置里可一键关闭。
- **0.4.0 · 日志行直接可点**（`ui.set-console-links`，API 1.21）：控制台里那条 `Preparing:` 现在带下划线，**点一下就把这条 SQL 还原进面板并弹出来**，同时复制到剪贴板，不用先选中文本、再切面板、再粘贴。日志行前面的时间戳 / 线程 / logger 前缀会自动剥掉。设置项 `consoleLinks` 可关。
- **已移除 · 还原后通知**：0.4.0 试过还原后弹一条带按钮的通知（`notifyAfterRestore`）；面板本来就会打开，通知反而多余，0.4.1 已移除。
- **0.4.1 · 控制台点击修好**：插件改为工作台就绪即激活，不用先开面板；点击链接时正确解析宿主传入的 JSON 取整行；高亮与链接规则兼容标准 logback / p6spy 时间戳前缀。
- **0.4.1 · 右键还原并复制**：给 `editor.context` 菜单新增 `MyBatis Log: 还原并复制 SQL` 命令（`restore-and-copy`），选中日志右键点一下即还原并把单行可执行 SQL 写入剪贴板。
- **0.4.1 · 点击自动配对参数并复制**（`run.output`，API 1.21）：授权后插件在内存里保留最近的控制台输出（最多 3000 行 / 1 MiB）；点任意一条 `Preparing:` 或 `Parameters:` 行，都会把同组的 `Preparing` + 紧随的 `Parameters`（批量执行时多行）+ `<== Total:` / `<== Updates:` 拼回来，**直接还原成带参数的可执行 SQL、复制到剪贴板并打开面板**。同一条语句重复出现时取最新的一次；点 `Parameters` 行会往前找最近的 `Preparing`（不跨过上一组的 `Total`）。未授权、日志在订阅前就已输出、或已滚出缓存时，退回只还原被点的这一行并提示 `?` 保持原样。

还原选项（引号、`NULL` 写法、关键字大写、补分号、美化/单行）统一在面板工具栏里调整，立即生效；设置面板只保留控制台高亮、可点击链接、状态栏与历史条数。

复制与一键粘贴：命令（右键还原并复制、复制全部）走宿主 `clipboard` 能力；面板卡片上的「复制」用 webview 剪贴板，若宿主限制了这条路径，会提示选中结果后手动 `Ctrl+C`。

## 用法

1. 打开右侧 `MyBatis Log` 面板，把控制台日志粘进输入框；或
2. 在编辑器里选中日志，按 `Alt+Shift+M`，面板会自动弹出并显示结果；
3. 点卡片上的「复制」或工具栏「复制全部」，把 SQL 贴到数据库客户端执行；或者在编辑器里选中日志直接**右键 → MyBatis Log: 还原并复制 SQL**，一步把可执行 SQL 放进剪贴板。

粘贴后停止输入约 1 秒会**自动记一条历史**，连续修改只保留最后一条，不会刷屏；点「还原 SQL」按钮或按 `Ctrl/⌘+Enter` 会立即另存一条。历史标签显示 `SQL 类型 · 条数 · SQL 开头`，在下拉里选一条点「载入」即可回到当时的输入，「删除」移除该条。

## 还原规则

| 日志里的参数 | 回填结果 | 说明 |
| --- | --- | --- |
| `1001(Long)` | `1001` | `Byte/Short/Integer/Long/Float/Double/BigDecimal/BigInteger` 等按数值原样，支持带包名 |
| `3.14(Double)` | `3.14` | 同上 |
| `true(Boolean)` | `true` | 布尔原样（SQL Server 需要 `1/0` 时请手动改） |
| `张三(String)` | `'张三'` | 字符串、日期、枚举、UUID、`byte[]` 等加引号 |
| `O'Brien(String)` | `'O''Brien'` | 内部单引号翻倍转义；双引号模式同理 |
| `2026-01-02 03:04:05.0(Timestamp)` | `'2026-01-02 03:04:05.0'` | 日期时间按字符串处理 |
| `null` / `null(String)` | `NULL` | 可在设置里改成 `null` |
| `(String)` | `''` | 空字符串，不是 `NULL` |
| `hello,world(String)` | `'hello,world'` | 值里含逗号不会被误拆成两个参数 |

没有 `Preparing` 前缀、但以 `select` / `insert` / `update` / `delete` 开头的输入，会当作单条 SQL 原样格式化。

## 权限

| 能力 | 风险 | 用途 |
| --- | --- | --- |
| `editor.read` | Low | 只读取当前聚焦编辑器的文档与选区，供 `还原选中的日志` 命令使用 |
| `storage` | Low | 本机保存输入框内容、面板选项与历史记录，卸载时随插件数据一起删除 |
| `clipboard` | Medium | 点「复制」时把还原好的 SQL 放进系统剪贴板（只在用户点击时发生） |
| `run.output` | Medium | 在受信任项目里接收 Run / Debug 控制台输出并只在内存保留最近若干行，用于点击日志行时配对 `Preparing` / `Parameters`；不写盘、不上传，重启即清空 |

**不申请**：`project.read`、`editor.write`、`net:*`、`process:*`、`fs:*`、`vcs.*`、`secrets`。插件读不到项目文件、写不了文件、不联网、不跑进程，也没有账号和后端。

## 构建

```sh
rustup target add wasm32-wasip2        # 只需一次
cargo +stable-x86_64-pc-windows-msvc build --release --target wasm32-wasip2
mkdir -p dist && cp target/wasm32-wasip2/release/openidea_plugin_mybatis_log.wasm dist/plugin.wasm
cargo +stable-x86_64-pc-windows-msvc test
python scripts/oiplugin.py check .
python scripts/oiplugin.py pack . --key ../openidea-stock-watch/.keys/jiusi.key --publisher jiusi \
  --out dist/jiusi.mybatis-log-0.4.1.oiplugin
python scripts/oiplugin.py verify dist/jiusi.mybatis-log-0.4.1.oiplugin
```

## 目录

| 路径 | 说明 |
| --- | --- |
| `plugin.toml` | 清单：id、版本、能力、命令、快捷键、视图、设置 |
| `src/restore/` | 纯文本还原逻辑，按职责拆分：`mod.rs` 入口与类型、`parse.rs` 各框架解析、`params.rs` 参数与占位符、`format.rs` 类型/风险与美化、`text.rs` 行清理（48 个单测） |
| `src/lib.rs` | WASM 侧：状态、命令、视图消息、设置与状态栏、事件订阅与点击配对（26 个单测） |
| `src/console.rs` / `src/console_link.rs` | 控制台高亮规则 / 可点击链接规则与输出配对逻辑（4 + 10 个单测） |
| `src/run_buffer.rs` | 最近控制台输出的内存环形缓存，处理跨块半行（5 个单测） |
| `web/index.html` | 沙箱面板，单文件；直接用浏览器打开可看本地预览 |
| `settings.schema.json` | 设置面板字段 |
| `vendor/openidea-plugin` | SDK 源码快照（API 1.21），保证离线可构建 |
| `scripts/oiplugin.py` | 打包、签名、校验；能力白名单已按官方 `capabilities.mdx` 补齐 |
| `publish/` | registry 条目与 PR 草稿 |

## 已知限制

- 没有 Java AST / 类型解析，也不读项目文件；这是纯文本还原，不是 SQL 解析器。
- 参数值里同时含逗号、又没有 `(Type)` 后缀时，切分可能不精确（MyBatis 标准日志都带类型后缀）。
- 关键字大写可能把同名的裸标识符一起大写，默认关闭；关闭时不影响任何 SQL 文本。
- 一次最多 300 条 SQL、输入 512 KiB，超出会截断并提示。
- 布尔值按 `true/false` 输出；SQL Server 需要 `1/0` 时请自行替换。
- 控制台配对只在**受信任项目**且**插件激活之后启动的运行**里生效（宿主限制：更早启动的运行不推送输出）；输出缓存只在内存、最多 3000 行 / 1 MiB，重启即清空。
- 宿主点击链接只传整行文本、不带行号，同一条语句在循环里重复打印时只能取**最新**的一次去配对参数。

## 发布状态

已上架 [OpenIDEA 社区插件市场](https://github.com/l0ng-ai/openidea-plugins)：

- 源码：https://github.com/haoyu688/openidea-mybatis-log
- 市场条目：`plugins/jiusi.mybatis-log.toml`
- Release：https://github.com/haoyu688/openidea-mybatis-log/releases/tag/v0.1.0
- 首次上架 PR：https://github.com/l0ng-ai/openidea-plugins/pull/117
- 本地 0.4.1 包：`dist/jiusi.mybatis-log-0.4.1.oiplugin`，用于 `Install from Disk` 验收；验收通过后再发 v0.4.1 Release 并更新 registry 条目。

`publish/` 里是 registry 条目与 PR 草稿；条目上的 `suggest` 会让插件出现在含 `pom.xml` / `logback-spring.xml` 等文件的项目下「Suggested for This Project」。

## 路线图

按「先不加权限，再加低权限」推进：

- **✅ 0.2.1 · 历史记录修好（已完成）**：停止输入自动保存、连续修改合并、可读标签、旧存储兼容。
- **✅ 0.2.0 · 零新能力增强（已完成，本地验收中）**：SQL 类型徽章与 logger 分组着色、耗时与 `Total:` / `Updates:` 影响行数、参数对照表、按类型与关键字筛选、静态风险提示、注释高亮，新增 Hibernate / P6Spy / log4j2 JSON 方言。仍只用 `editor.read` + `storage` 两个 Low，**不需要重新授权**。
- **✅ 0.3.0 · 控制台高亮（已完成）**：用 `ui.set-console-rules`（API 1.12）把 Preparing / Parameters 按 SQL 语法着色，异常行整行标红。插件只下发正则与颜色，不读取控制台文本，也不需要新权限。
- **✅ 0.4.0 · 日志行可点（已完成）**：`ui.set-console-links`（API 1.21）给 `Preparing:` 行挂可点击区域，点击即还原并弹面板。
- **✅ 0.4.1 · 贴地好用（已完成）**：右键还原并复制、点击自动配对 Parameters（`run.output`）、多框架日志；同时精简掉通知与重复开关。
- **0.5.0 · 日志文件跟随（计划）**：用 `files-changed` + `subscribe-paths`（API 1.3）监听项目内 `*.log`，配合 `project.read` 增量读取新增行并自动还原，逼近 IDEA 原版「自动出 SQL」的体验。新增的 `events` + `project.read` 仍是 Low，但会触发一次「Needs permission」重新授权。

**明确不做**：写回或修改 Run/Debug 控制台内容、直接执行 SQL（IDE 已有 Database 工具窗，且会引入数据库连接权限）、读取项目外日志（`fs.read:` 是 High）、上传任何日志。

## 交流

技术交流Q群：700072697

## 许可

Apache-2.0。
