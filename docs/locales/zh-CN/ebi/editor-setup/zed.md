# Zed

Zed 扩展（`editor/crates/ebi/editors/zed`）通过 stdio 连接到 `shrimply ebi lsp`。

## 安装

在仓库根目录下构建并安装该扩展：

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```

安装 [Shrimply CLI](../../editor/cli.md) 或将独立的 `ebi-lsp` 放入 `PATH`；详见[语言服务器](language-server.md)。

## 配置

如需指向自定义可执行文件或固定 `.shrimplydb` 项目上下文，请在 Zed 的 `settings.json` 中添加：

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
