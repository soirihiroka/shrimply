# Zed

Zed 拡張機能（`editor/crates/ebi/editors/zed`）は、stdio 経由で `shrimply ebi lsp` に
直接接続します。カスタムのバイナリやプロジェクトを指定するには、Zed の `settings.json` に
以下を追加します。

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

リポジトリのルートからローカルでビルドしてインストールするには、以下を実行します。

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```
