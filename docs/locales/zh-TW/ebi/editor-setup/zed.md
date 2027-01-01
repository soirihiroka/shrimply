# Zed

Zed 擴充功能（`editor/crates/ebi/editors/zed`）會透過 stdio 連線至 `shrimply ebi lsp`。

## 安裝

從儲存庫根目錄建置並安裝擴充功能：

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```

安裝 [Shrimply CLI](../../editor/cli.md) 或將獨立的 `ebi-lsp` 放入 `PATH`；請參閱[語言伺服器](language-server.md)。

## 設定

若要指定自訂執行檔或固定 `.shrimplydb` 專案內容，請將以下設定加入 Zed 的 `settings.json`：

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
        "arguments": ["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]
      }
    }
  }
}
```
