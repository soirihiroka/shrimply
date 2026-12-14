# 編輯器開發

從原始碼建置 Shrimply 至少需要 **70 GB** 的可用磁碟空間（**建議 200 GB 以上**）。所有 Rust 指令皆透過根目錄的 `Makefile` 執行。

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` 會建置並啟動 Shrimply，並將紀錄檔寫入 `target/shrimply-dev.log`。

## Nix

需要 Nix 2.27+（x86_64 Linux）並使用 [NixOS CUDA 二進位快取](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache)：

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

執行 `nix develop --accept-flake-config` 以進入開發殼層。

## 網頁建置

需要 `wasm32-unknown-unknown` 目標、Clang、Emscripten、Bun、`uv` 以及與 `Cargo.lock` 相符的 `wasm-bindgen` CLI：

```console
$ make dev-nori-web
```

`make nori-web` 會將靜態網站建置至 `target/nori-web/site`（請透過 HTTPS 或在已啟用 WebGPU 與 File System Access 的 Chromium 中以 loopback 位址提供服務）。`make nori-web-check` 會檢查瀏覽器目標。

## 工具覆寫

- **Slang**：建置期間會自動下載；設定 `SLANG_LIBRARY_DIR` 與 `SLANG_INCLUDE_DIR` 可使用本機複本。
- **SPIR-V 工具**：若位於 `PATH` 之外，請設定 `SPIRV_OPT` 與 `SPIRV_VAL`。
- **FFmpeg**：`make linux-ffmpeg` 會從 `external/ffmpeg` 建置鎖定版本的 FFmpeg。

## 檢查與 Docker

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` 在 macOS 上會略過 Python 與文件檢查。

## 視窗自動化與佈景主題覆寫

使用 `SHRIMPLY_NORI_INSPECT=1` 執行除錯建置（傳入專案路徑即可開啟編輯器視窗），並在 stdin 上傳送以換行符號分隔的 JSON 請求（`wait_for`、`snapshot`、`click`、`move`、`drag`、`scroll`、`press`、`type`、`screenshot`、`close`）；回應會依 `id` 對應並輸出至 stdout。

```json
{"id":0,"method":"wait_for","selector":"button.project-menu","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":4,"method":"close"}
```

可選的環境變數會在啟動時覆寫已儲存的外觀設定：

| 變數 | 範例 | 效果 |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | 覆寫視窗樣式（macOS 上為 `liquid-glass`，Android 上為 `material-expressive`，其他平台為 `adwaita`）。 |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | 覆寫佈景主題強調色（以及 Material Expressive 種子色彩）。 |

## 授權條款

Shrimply 採用 GNU General Public License 第 3 版或更新版本授權。關於非自由 GPU SDK、相機 RAW 與 FDK AAC 條款，請參閱[授權條款](../licenses.md#nonfree-sdk-and-codec-terms)；關於相機 RAW 背景工作程序設定，請參閱[非自由編解碼器](integrations/nonfree-codecs.md)。
