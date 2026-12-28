# 編輯器開發

從原始碼建置 Shrimply 至少需要 **70 GB** 的可用磁碟空間（**建議 200 GB 以上**）。請透過根目錄的 `Makefile` 執行所有 Rust 建置與檢查任務。

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` 會建置並啟動 Shrimply，並將記錄輸出至 `target/shrimply-dev.log`。

## Nix

需要 x86-64 Linux 上的 Nix 2.27+，並使用[NixOS CUDA 二進位快取](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache)：

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

執行 `nix develop --accept-flake-config` 以開啟互動式開發殼層。

## 網頁建置

需要 `wasm32-unknown-unknown` 目標、Clang、Emscripten、Bun、`uv` 以及 `Cargo.lock` 中鎖定版本的 `wasm-bindgen` CLI：

```console
$ git submodule update --init --recursive
$ make dev-nori-web
```

`make nori-web` 會將靜態網站建置至 `target/nori-web/site`（請透過 HTTPS 或 `localhost` 提供服務；瀏覽器儲存空間與用法請參閱[網頁](web.md)），而 `make nori-web-check` 會檢查瀏覽器目標。

## 工具覆寫、檢查與 Docker

- **Slang：** 於建置期間自動下載；若要使用本機安裝，請設定 `SLANG_LIBRARY_DIR` 與 `SLANG_INCLUDE_DIR`。
- **SPIR-V 工具：** 當位於 `PATH` 之外時，請設定 `SPIRV_OPT` 與 `SPIRV_VAL`。
- **FFmpeg：** `make linux-ffmpeg` 會建置 `external/ffmpeg` 下鎖定的版本。

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` 在 macOS 上會略過 Python 與文件檢查。

## 視窗自動化與佈景主題覆寫

使用 `SHRIMPLY_NORI_INSPECT=1` 啟動除錯建置（傳入專案路徑即可開啟編輯器視窗），並在 stdin 上傳送以換行符號分隔的 JSON 命令（`wait_for`、`snapshot`、`click`、`move`、`drag`、`scroll`、`press`、`type`、`screenshot`、`close`）；回應會依 `id` 對應並輸出至 stdout：

```json
{"id":0,"method":"wait_for","selector":"preview","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":3,"method":"screenshot","crop":"preview","path":"/tmp/nori-preview.png"}
{"id":4,"method":"screenshot","crop":[16,48,280,120],"path":"/tmp/nori-detail.png"}
{"id":5,"method":"click","target":"button.project-menu"}
{"id":6,"method":"close"}
```

請先等待 `wait_for` 回覆，再發出依賴編輯器就緒狀態的指令。省略 `crop` 即可擷取整個畫面。若要擷取部分區域，請使用 `snapshot` 中的節點 ID（例如 `preview`、`inspector` 或 `timeline`），或其邏輯視窗座標的 `[x, y, width, height]` 邊界。Ika 會擷取合成後的像素（包含任何重疊的 UI）。Nori 會考量視窗內距與顯示縮放比例，向外四捨五入至整數像素，並裁切至畫面範圍。回覆內容包含實體像素的 `origin`、`width` 與 `height`。空白或完全超出畫面的裁切會回傳錯誤且不寫入檔案。

| 環境變數 | 範例 | 效果 |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | 覆寫視窗樣式（macOS 上為 `liquid-glass`，Android 上為 `material-expressive`，其他平台為 `adwaita`）。 |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | 覆寫佈景主題強調色（以及 Material Expressive 種子色彩）。 |

## 授權條款

Shrimply 採用 GNU General Public License 第 3 版或更新版本授權。關於非自由 GPU SDK、相機 RAW、FDK AAC 與模型權重的條款，請參閱[授權條款](../licenses.md)。
