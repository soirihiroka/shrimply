# VS Code

VS Code 扩展（`editor/crates/ebi/editors/vscode`）提供 `.ebi` 文件的语法高亮，并连接到 `shrimply ebi lsp`。该扩展在不受信任的工作区中处于禁用状态。

## 安装

在本地构建并安装 VSIX 扩展包：

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```

安装 [Shrimply CLI](../../editor/cli.md) 或将独立的 `ebi-lsp` 放入 `PATH`；详见[语言服务器](language-server.md)。

## 配置与编辑

- 双击推断类型的内联提示（inlay hint）即可插入显式的 `: Type` 类型注解。
- 设置 `ebi.server.path` 可覆盖可执行文件路径，或设置 `ebi.server.arguments`（例如 `["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]`）以固定项目上下文，然后重新加载 VS Code 窗口。
