# Zed

Zed 拡張機能（`editor/crates/ebi/editors/zed`）は stdio 経由で `shrimply ebi lsp` に接続します。

## セットアップ

リポジトリルートから拡張機能をビルドしてインストールします:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```

[Shrimply CLI](../../editor/cli.md) をインストールするか、スタンドアロンの `ebi-lsp` を `PATH` に配置してください。[言語サーバー](language-server.md)を参照してください。

## 設定

カスタムの実行ファイルを指定するか、`.shrimplydb` プロジェクトコンテキストを固定するには、Zed の `settings.json` に以下を追加してください:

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
