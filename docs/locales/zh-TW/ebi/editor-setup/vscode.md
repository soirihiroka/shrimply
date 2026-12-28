# VS Code

VS Code 擴充功能（`editor/crates/ebi/editors/vscode`）提供 `.ebi` 語法突顯，並連線至 `shrimply ebi lsp`。此擴充功能在不受信任的工作區中會停用。

## 安裝

在本機建置並安裝 VSIX：

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```

安裝 [Shrimply CLI](../../editor/cli.md) 或將獨立的 `ebi-lsp` 放入 `PATH`；請參閱[語言伺服器](language-server.md)。

## 設定與編輯

- 連按兩下推斷型別的行內提示（inlay hint），即可插入其明確的 `: Type` 型別註記。
- 設定 `ebi.server.path` 可覆寫執行檔路徑，或設定 `ebi.server.arguments`（例如 `["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]`）以固定專案內容，然後重新載入 VS Code 視窗。
