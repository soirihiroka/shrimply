# Zed

Zed 擴充功能（`editor/crates/ebi/editors/zed`）會透過 stdio 直接連線至 `shrimply ebi lsp`。若要指定自訂執行檔或專案，請將以下設定加入 Zed 的 `settings.json`：

```json
{
  "languages": {
    "Ebi": {
      "language_servers": ["ebi-lsp"],
      "semantic_tokens": "full",
      "inlay_hints": { "enabled": true }
    }
  },
  "lsp": {
    "ebi-lsp": {
      "binary": {
        "path": "/absolute/path/to/shrimply",
        "arguments": ["ebi", "lsp", "--project", "/path/to/project.shrimp"]
      }
    }
  }
}
```

從儲存庫根目錄於本機建置並安裝：

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```
