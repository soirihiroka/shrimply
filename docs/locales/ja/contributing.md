# コントリビューション

変更を提出する前に、[コントリビューション規約](https://github.com/soirihiroka/shrimply/blob/main/CONTRIBUTING.md)をお読みください。

## ドキュメント

ドキュメントでは `docs/package.json` で固定されたバージョンの Bun を使用します。Ebi プレイグラウンドのために、rustup 経由で Rust をインストールし、Clang をインストールしてください。Linux および macOS では、ビルド時に必要に応じて Rust WebAssembly ターゲットがインストールされ、固定バージョンの wasm-bindgen CLI がダウンロードされます。

リポジトリのルートから、ドキュメントで使用するアイコンをチェックアウトします。

```console
$ git submodule update --init external/adwaita-icon-theme external/icon-development-kit
```

`docs/` から `bun install --frozen-lockfile` および `bun run dev` を実行するとライブプレビューが起動します。リポジトリのルートから `make docs-check` を実行すると、リンクとアンカーが検証され、`docs/build/` がビルドされます。

Cloudflare Pages を使用する場合は、リポジトリのルートを基準とし、ビルドコマンドに `make docs`、出力ディレクトリに `docs/build` を指定してください。
