# MyBatis Log 0.4.1

控制台里点一下日志行，带参数的 SQL 直接进剪贴板。

- **控制台点击自动配对并复制**：授权 `run.output` 后，插件在内存里保留最近的控制台输出（最多 3000 行 / 1 MiB，不写盘、不上传）。点 Run / Debug 控制台里的 `Preparing:` 或 `Parameters:` 行，会把同组的 Preparing + 紧随的 Parameters（批量执行时多行）+ `<== Total:` / `<== Updates:` 拼回来，还原成带参数的可执行 SQL，**同时自动复制到剪贴板**并打开右侧面板。点击后直接到数据库客户端 Ctrl+V 即可。
- **编辑器右键「还原并复制 SQL」**：选中日志 → 右键 → MyBatis Log: 还原并复制 SQL，多条以 `;` 结尾逐行排列放进剪贴板，一步到位。
- **多框架日志适配**：MyBatis / MyBatis-Plus（前缀变体、ANSI 彩色、log4j2 JSON、批量多组 Parameters）、Hibernate 5/6/7（含 6.3 新绑定格式与多行 format_sql）、ShardingSphere Actual SQL、p6spy（默认 / MyBatis-Plus / 自定义）、log4jdbc、jOOQ、EclipseLink、Spring JdbcTemplate。
- **修复控制台不生效**：链接规则误用 `(?i)` 被宿主拒绝且错误被吞；插件懒激活导致不开面板时规则不下发；点击参数取错字段（应取 JSON 的 `line`）；整行高亮锚定行首导致带时间戳的日志匹配不上。
- **精简界面**：移除还原后通知、去掉参数表/风险提示开关（常显）；还原选项统一在面板工具栏调整；设置面板只保留控制台高亮、可点击链接、状态栏、历史条数；控制台高亮规则精简为按行分类 + DML/子句关键字。
- 权限：在原有 `editor.read` + `storage` + `clipboard` 基础上新增 `run.output`（Medium，仅在受信任项目生效），用于点击时配对 Preparing / Parameters；只存本机内存、不写盘、不上传。最低要求 OpenIDEA 0.1.58（Plugin API ^1.21）；旧版 0.4.0 继续可用。

技术交流Q群：700072697
