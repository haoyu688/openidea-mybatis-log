# 更新 PR：jiusi.mybatis-log → 0.4.1

> 提给 [l0ng-ai/openidea-plugins](https://github.com/l0ng-ai/openidea-plugins) 的更新 PR 正文。

## 标题

```
Update jiusi.mybatis-log to 0.4.1
```

## 正文

```markdown
### jiusi.mybatis-log → 0.4.1

Adds `0.4.1` to the version list; earlier versions stay published for older `engines.openidea`. Release:
https://github.com/haoyu688/openidea-mybatis-log/releases/tag/v0.4.1

#### What changed

- **Console click restores and copies**: clicking a `Preparing:` or `Parameters:` line in the Run/Debug console now pairs the statement with its parameters from recent console output, fills them in, copies the runnable SQL to the clipboard and opens the panel.
- **Editor context menu**: "MyBatis Log: 还原并复制 SQL" restores the selected log and puts the runnable SQL (one statement per line, semicolon-terminated) on the clipboard.
- **More log formats**: MyBatis / MyBatis-Plus variants (ANSI, log4j2 JSON, batched parameter sets), Hibernate 5/6/7 bindings and multi-line `format_sql`, ShardingSphere, p6spy, log4jdbc, jOOQ, EclipseLink, Spring JdbcTemplate.
- **Fixes**: console link rules no longer use unsupported inline regex flags, rules are registered at activation, the clicked whole line is read from the host JSON argument, and line-level highlighting matches timestamped logback/p6spy lines.
- **Simplification**: removed the optional post-restore notification; parameter table and risk hints are always shown; restore display options live in the panel toolbar; fewer/cleaner console colour rules.

#### Capability change

Adds `run.output` (Medium, trusted projects only) so a click can pair the adjacent `Preparing` / `Parameters` lines. The plugin keeps recent console output in memory only (3000 lines / 1 MiB ring buffer), never writes it to disk, uploads it or inspects it for anything else; the highlight and link matching itself is still done by the host. When the grant is absent the click still restores the clicked line and warns that placeholders remain.

#### Package

`jiusi.mybatis-log-0.4.1.oiplugin`, built from source for plugin API `^1.21`, signed by publisher `jiusi`. SHA-256 is in the version entry. No `project.read`, `editor.write`, `net:*` or `process:*` capability is requested.
```
