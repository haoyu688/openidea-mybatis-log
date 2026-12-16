# MyBatis Log 0.4.0

Preparing / Parameters 不再是两行天书——还原成能直接执行的 SQL。

0.4.0 的重点是**日志行本身就是入口**：在 Run / Debug 控制台里，那条 `Preparing:` 现在带可点击区域，**点一下就把这条 SQL 还原进面板并弹出来**。此前得先选中一段日志、切到面板、再粘进去——三步变一步。

日志行前面的时间戳 / 线程 / logger 前缀会先剥掉，只保留 `==> Preparing: ...`。

只给 `Preparing` 行挂链接。单点一行 `Parameters` 没有语句可附着，还原出来必然是空的，挂了反而误导。

还原之后（批量还原或点控制台还原）还能弹一条通知，上面直接有「复制」「打开面板」两个按钮。整天关着面板写代码的人不用再去面板里翻。这个默认是关的——不想被通知打断的人不该被迫改设置。

新增命令 `restore-console-line`、`copy-all`；新增设置项 `consoleLinks`（默认开）、`notifyAfterRestore`（默认关）。

仍然不读取控制台文本，权限不变（`editor.read` + `storage` + `clipboard`）。

技术交流Q群：700072697
