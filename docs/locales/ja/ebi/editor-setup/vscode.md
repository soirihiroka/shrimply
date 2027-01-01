# VS Code

VS Code 拡張機能（`editor/crates/ebi/editors/vscode`）は、`.ebi` 向けの構文ハイライトを提供し、`shrimply ebi lsp` に接続します。信頼されていないワークスペースでは拡張機能は無効になります。

## セットアップ

VSIX をローカルでビルドしてインストールします:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```

[Shrimply CLI](../../editor/cli.md) をインストールするか、スタンドアロンの `ebi-lsp` を `PATH` に配置してください。[言語サーバー](language-server.md)を参照してください。

## 設定と編集

- 推論された型のインレイヒントをダブルクリックすると、明示的な `: Type` アノテーションを挿入できます。
- 実行ファイルのパスを上書きするには `ebi.server.path` を、プロジェクトコンテキストを固定するには `ebi.server.arguments`（例: `["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]`）を設定し、VS Code ウィンドウを再読み込みしてください。
