# Ebi の開発

リポジトリのルートからアイコンのサブモジュールを初期化し、Ebi ワークスペースをビルドまたはチェックします。

```console
$ git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
$ make -C editor/crates/ebi build
$ make ebi-check
```

WebAssembly ブラウザープレーヤーを `editor/crates/ebi/target/web` にビルドするには、`wasm32-unknown-unknown` ターゲット、Clang、Bun、および `Cargo.lock` で固定されたバージョンの `wasm-bindgen` をインストールしてから、`make -C editor/crates/ebi web` を実行してください。

## 同梱されているアートワークとフォント

Ebi には、それぞれのオープンソースライセンスの下でサードパーティのアイコンカタログと数式フォントが同梱されています。

- **Microsoft Fluent UI System Icons**（MIT） — [Fluent UI System Icons ライセンス](../_ebi/Fluent-LICENSE)
- **Google Material Symbols**（Apache 2.0） — [Material Symbols ライセンス](../_ebi/Material-LICENSE)
- **RaTeX**（MIT）および **KaTeX 数式フォント**（SIL Open Font License 1.1） — [THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md) を参照してください
