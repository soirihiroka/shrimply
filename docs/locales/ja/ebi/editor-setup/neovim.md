# Neovim

Neovim 連携機能は `.ebi` ファイルと従来の `.sanim` ファイルをサポートしています。
Neovim 0.11 以降と組み込みの LSP クライアントを使用します。

## セットアップ

Shrimply リポジトリをクローンし、チェックアウト先の絶対パスを指定して
以下を `init.lua` に追加します。

```lua
vim.opt.runtimepath:prepend('/path/to/shrimply/editor/crates/ebi/editors/neovim')
vim.lsp.enable('ebi')
```

これらの行は、`init.lua` 内の明示的な `filetype on` または
`filetype plugin indent on` コマンドよりも前に配置してください。

[Shrimply CLI](../../editor/cli.md) をインストールするか、スタンドアロン版の `ebi-lsp` を
`PATH` に配置します。スタンドアロン版のビルドコマンドとプロジェクト実値の表示については、
[言語サーバーのセットアップ](language-server.md)を参照してください。Ebi ファイルを開き、
`:checkhealth vim.lsp` を実行してサーバーがアタッチされているか確認できます。

起動コマンドを上書きするには、`vim.lsp.enable('ebi')` の前に以下を追加します。
保存された各ファイルから Shrimply がプロジェクトを自動検出するようにするには、
`--project` とそのパスを省略してください。

```lua
vim.lsp.config('ebi', {
  cmd = { '/path/to/shrimply', 'ebi', 'lsp', '--project', '/path/to/project.shrimplydb' },
})
```

任意の場所に配置したスタンドアロン実行ファイルを使用する場合は、
`cmd = { '/path/to/ebi-lsp' }` を指定してください。

## 編集機能

Ebi のバッファーでは `#` によるコメントと 4 スペースのインデントが使用されます。
言語サーバーはセマンティックハイライトと診断情報を提供します。ホバー表示には `K`、
インサートモードでの補完には `Ctrl-X Ctrl-O` を押してください。定義へ移動するには
`:lua vim.lsp.buf.definition()`、バッファーをフォーマットするには
`:lua vim.lsp.buf.format()` を使用します。現在のバッファーで推論された型ヒントを
表示するには、`:lua vim.lsp.inlay_hint.enable(true, { bufnr = 0 })` を実行してください。
