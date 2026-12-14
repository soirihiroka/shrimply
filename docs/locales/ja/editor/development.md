# エディターの開発

Shrimply をソースからビルドするには、少なくとも **70 GB** の空きディスク容量が必要です（**200 GB 以上推奨**）。すべての Rust コマンドはルートの `Makefile` を通じて実行します。

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` は Shrimply をビルドして起動し、`target/shrimply-dev.log` にログを出力します。

## Nix

Nix 2.27 以降（x86_64 Linux）が必要であり、[NixOS CUDA バイナリキャッシュ](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache)を使用します。

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

開発用シェルを起動するには `nix develop --accept-flake-config` を実行します。

## Web ビルド

`wasm32-unknown-unknown` ターゲット、Clang、Emscripten、Bun、`uv`、および `Cargo.lock` と一致する `wasm-bindgen` CLI が必要です。

```console
$ make dev-nori-web
```

`make nori-web` は静的サイトを `target/nori-web/site` にビルドします（WebGPU と File System Access を有効にした Chromium で、HTTPS またはループバック経由で配信してください）。`make nori-web-check` はブラウザーターゲットをチェックします。

## ツールのオーバーライド

- **Slang**: ビルド中にダウンロードされます。ローカルのコピーを使用するには、`SLANG_LIBRARY_DIR` と `SLANG_INCLUDE_DIR` を設定してください。
- **SPIR-V ツール**: `PATH` 以外の場所にある場合は `SPIRV_OPT` と `SPIRV_VAL` を設定してください。
- **FFmpeg**: `make linux-ffmpeg` は `external/ffmpeg` から固定バージョンの FFmpeg をビルドします。

## チェックと Docker

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

macOS では、`make check` は Python およびドキュメントのチェックをスキップします。

## ウィンドウの自動化とテーマのオーバーライド

`SHRIMPLY_NORI_INSPECT=1` を付けてデバッグビルドを実行し（エディターウィンドウを開くにはプロジェクトパスを渡します）、stdin から改行区切りの JSON リクエスト（`wait_for`、`snapshot`、`click`、`move`、`drag`、`scroll`、`press`、`type`、`screenshot`、`close`）を送信します。応答は `id` で対応付けられて stdout に返されます。

```json
{"id":0,"method":"wait_for","selector":"button.project-menu","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":4,"method":"close"}
```

オプションの環境変数を使用すると、起動時に保存済みの外観を上書きできます。

| 変数 | 例 | 効果 |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | ウィンドウスタイルを上書きします（macOS では `liquid-glass`、Android では `material-expressive`、その他では `adwaita`）。 |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | テーマのアクセントカラー（および Material Expressive のシード）を上書きします。 |

## ライセンス

Shrimply は GNU General Public License（バージョン 3 以降）の下でライセンスされています。非フリーな GPU SDK、カメラ RAW、および FDK AAC の規約については[ライセンス](../licenses.md#nonfree-sdk-and-codec-terms)を、カメラ RAW ワーカーのセットアップについては[非フリーコーデック](integrations/nonfree-codecs.md)を参照してください。
