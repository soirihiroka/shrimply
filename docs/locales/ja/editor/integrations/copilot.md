# GitHub Copilot

Shrimply では、クリップインスペクターの **ソース** タブで[プロパティ式](../../ebi/expressions.md)や `.ebi` ファイルを編集する際に、GitHub Copilot のインライン提案を表示できます。アニメーションを見るには **プレビュー**、コードに戻るには **ソース** を選択してください。

## セットアップ

1. **設定 → 連携 → GitHub Copilot** を開きます。
2. **インストール** が表示されている場合は選択し、スタンドアロンの [GitHub Copilot 言語サーバー](https://github.com/github/copilot-language-server-release#readme)を npm からダウンロードします。Shrimply はダウンロードを検証し、ユーザーアカウント向けにインストールします。Shrimply がすでに `PATH` 上で `copilot-language-server` を検出している場合、この手順はスキップできます。
3. **ログイン** を選択し、Shrimply に表示されるデバイスコードを、開いた GitHub のページに入力します。

インストーラーは x64 および ARM64 の Linux、macOS、Windows に対応しています。Node.js、npm、Bun がインストールされていなくても動作します。

保存されたログイン情報は、次回以降の起動時に自動的に復元されます。

## インライン提案

サインインしたまま提案のオン・オフを切り替えるには、**GitHub Copilot** の下にある **インライン提案** トグルを使用します。有効にすると、Shrimply は編集中の式と関連する Ebi リファレンステキスト、または編集中の Ebi ファイルのソースを GitHub Copilot と共有します。

提案は行末に表示されます。

- <kbd>Tab</kbd>: 提案を受け入れる
- <kbd>Esc</kbd>: 提案を非表示にする
- <kbd>Ctrl+Shift+Space</kbd>: 手動で提案をリクエストする
