# Zed

Zed 扩展（`editor/crates/ebi/editors/zed`）通过 stdio 直接连接到 `shrimply ebi lsp`。如需指向自定义二进制文件或项目，请在 Zed 的 `settings.json` 中添加：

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

在仓库根目录下进行本地构建并安装：

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```
