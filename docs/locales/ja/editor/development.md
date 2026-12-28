# エディターの開発

Shrimply をソースからビルドするには、少なくとも **70 GB** の空きディスク容量が必要です（**200 GB 以上推奨**）。すべての Rust のビルドおよびチェックタスクはルートの `Makefile` を通じて実行してください。

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` は Shrimply をビルドして起動し、`target/shrimply-dev.log` にログを出力します。

## Nix

x86-64 Linux 上の Nix 2.27 以降が必要であり、[NixOS CUDA バイナリキャッシュ](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache)を使用します。

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

対話型の開発用シェルを起動するには `nix develop --accept-flake-config` を実行します。

## Web ビルド

`wasm32-unknown-unknown` ターゲット、Clang、Emscripten、Bun、`uv`、および `Cargo.lock` で固定されたバージョンの `wasm-bindgen` CLI が必要です。

```console
$ git submodule update --init --recursive
$ make dev-nori-web
```

`make nori-web` は静的サイトを `target/nori-web/site` にビルドし（HTTPS または `localhost` 経由で配信してください。ブラウザーのストレージと使い方については [Web](web.md) を参照）、`make nori-web-check` はブラウザーターゲットをチェックします。

## ツールのオーバーライド、チェック、Docker

- **Slang:** ビルド中に自動でダウンロードされます。ローカルインストールを使用するには、`SLANG_LIBRARY_DIR` と `SLANG_INCLUDE_DIR` を設定してください。
- **SPIR-V ツール:** `PATH` 外にある場合は `SPIRV_OPT` と `SPIRV_VAL` を設定してください。
- **FFmpeg:** `make linux-ffmpeg` は `external/ffmpeg` 下の固定チェックアウトをビルドします。

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

macOS では、`make check` は Python およびドキュメントのチェックをスキップします。

## ウィンドウの自動化とテーマのオーバーライド

`SHRIMPLY_NORI_INSPECT=1` を付けてデバッグビルドを起動し（エディターウィンドウを開くにはプロジェクトパスを渡します）、stdin に改行区切りの JSON コマンド（`wait_for`、`snapshot`、`click`、`move`、`drag`、`scroll`、`press`、`type`、`screenshot`、`close`）を送信します。応答は `id` で対応付けられて stdout に届きます。

```json
{"id":0,"method":"wait_for","selector":"preview","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":3,"method":"screenshot","crop":"preview","path":"/tmp/nori-preview.png"}
{"id":4,"method":"screenshot","crop":[16,48,280,120],"path":"/tmp/nori-detail.png"}
{"id":5,"method":"click","target":"button.project-menu"}
{"id":6,"method":"close"}
```

エディターの準備完了に依存するコマンドを発行する前に、`wait_for` の応答を待ってください。フレーム全体をキャプチャする場合は `crop` を省略します。一部をキャプチャする場合は、`snapshot` のノード ID（`preview`、`inspector`、`timeline` など）または論理ウィンドウ座標での `[x, y, width, height]` 範囲を指定します。Ika は重なり合う UI を含めた合成済みピクセルをキャプチャします。Nori はウィンドウインセットとディスプレイ倍率を考慮し、外側へ整数ピクセルに丸めてフレーム内にクリッピングします。応答には物理ピクセルの `origin`、`width`、`height` が含まれます。空の範囲または完全に画面外の範囲を指定すると、ファイルを書き出さずにエラーが返ります。

| 環境変数 | 例 | 効果 |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | ウィンドウスタイルを上書きします（macOS では `liquid-glass`、Android では `material-expressive`、その他では `adwaita`）。 |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | テーマのアクセントカラー（および Material Expressive のシード）を上書きします。 |

## ライセンス

Shrimply は GNU General Public License（バージョン 3 以降）の下でライセンスされています。非フリーな GPU SDK、カメラ RAW、FDK AAC、およびモデルウェイトの規約については[ライセンス](../licenses.md)を参照してください。
