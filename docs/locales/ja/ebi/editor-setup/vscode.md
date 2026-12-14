# VS Code

VS Code 拡張機能（`editor/crates/ebi/editors/vscode`）は、`.ebi` 向けの
TextMate 構文ハイライトを提供し、`shrimply ebi lsp` に接続します。

* 推論された型のインレイヒントをダブルクリックすると、明示的な `: Type` アノテーションを
  挿入できます。
* 実行ファイルのパスを上書きするには `ebi.server.path` を、プロジェクトコンテキストを
  固定するには `ebi.server.arguments`（例:
  `["ebi", "lsp", "--project", "/path/to/project.shrimp"]`）を設定します。サーバー設定を
  変更した後は VS Code ウィンドウを再読み込みしてください。
* 信頼されていないワークスペースでは拡張機能は無効になります。

VSIX をローカルでビルドしてインストールするには、以下を実行します。

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```
