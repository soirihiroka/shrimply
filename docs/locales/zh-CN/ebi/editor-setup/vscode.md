# VS Code

VS Code 扩展（`editor/crates/ebi/editors/vscode`）提供 `.ebi` 文件的 TextMate 语法高亮，并连接到 `shrimply ebi lsp`。

* 双击推断类型的内联提示（inlay hint）即可插入显式的 `: Type` 类型注解。
* 设置 `ebi.server.path` 可覆盖可执行文件路径，或设置 `ebi.server.arguments`（例如 `["ebi", "lsp", "--project", "/path/to/project.shrimp"]`）以固定项目上下文。更改服务器设置后，请重新加载 VS Code 窗口。
* 该扩展在不受信任的工作区中处于禁用状态。

在本地构建并安装 VSIX 扩展包：

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```
