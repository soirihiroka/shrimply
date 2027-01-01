# 言語サーバー

VS Code、Zed、および Neovim の連携機能は、`PATH` 上、`~/.local/bin/shrimply`、
および標準の macOS アプリケーションの配置場所にある
[Shrimply CLI](../../editor/cli.md) を順に探索し、見つからない場合は `PATH` 上の
スタンドアロン版 `ebi-lsp` にフォールバックします。

## ホバーでのプロジェクト実値の表示

`shrimply ebi lsp` を使用している場合、保存済みの `.ebi` ファイル内で `reflect(...)`
入力にカーソルを合わせると、実行中の Shrimply プロジェクトセッション内で一致する
各クリップについて解決された値が表示されます。上位ディレクトリにあるプロジェクトは
自動的に検出されますが、`--project /path/to/project.shrimplydb` を明示的に指定することも
できます。最新の値を表示するにはバッファーを保存してください。

## その他の LSP 対応エディター

標準の stdio LSP クライアントを備えたエディターであれば、`shrimply ebi lsp`
（または `make -C editor/crates/ebi lsp-build` でビルドしたスタンドアロン版の `ebi-lsp`）
を実行できます。
