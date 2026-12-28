# CLI

[桌面版 CLI 安裝程式](../editor/cli.md)會同時新增 `ebi` 與 `shrimply`。您可以直接使用 `ebi` 或透過 `shrimply ebi` 執行 Ebi 工具。獨立的 `ebi` 執行檔也支援這些工具。

```console
$ shrimply ebi check scene.ebi
$ shrimply ebi watch scene.ebi --output preview.png
$ shrimply ebi render scene.ebi --time 500ms --output frame.png
$ shrimply ebi render deck.ebi --page 2 --output slide-02.png
$ shrimply ebi pages deck.ebi --output slides/
$ shrimply ebi video scene.ebi --output animation.mp4
```

## 腳本與互動式工作階段

`ebi run FILE` 會印出最後一個運算式或明確 `return` 的值。沒有結果的進入點會印出 `()`。使用 `ebi run -` 可從標準輸入讀取，或加上 `--json` 以取得結構化結果。

```console
$ printf 'let price = 12\nprice * 3\n' | ebi run -
36
$ ebi repl
```

在 Ebi 提示字元中，輸入運算式或定義函式。

```ebi-repl
> let price = 12
> fn triple(value: Number): Number {
...     return value * 3
... }
> triple(price)
36
```

在 REPL 中，按 Tab 鍵可自動補全 Ebi 名稱、成員與具名引數。使用方向鍵可編輯目前輸入行或叫出工作階段歷史紀錄。未閉合的區塊與呼叫會在 `...` 提示字元繼續輸入。Ctrl-C 會清除目前輸入，`.reset` 會清除工作階段中的定義，而 Ctrl-D 或 `.exit` 則會關閉工作階段。對於標準輸入與 REPL，匯入項目與資源會從目前目錄解析；對於 `ebi run FILE`，則從腳本所在目錄解析。這兩個子命令也都能在 `shrimply ebi` 下使用。

## 子命令

* `lint`：剖析並型別檢查進入點檔案及其匯入項目，在不載入資料資源或建置影格的情況下回報靜態效能警告。
* `check`：完整求值各數值、驗證視覺合約，並強制執行原生幾何檢查。
* `fmt FILE`：在不進行求值的情況下印出標準格式化的原始碼。若需要變更，使用 `--check` 會以結束代碼 1 退出；使用 `--write` 會以不可分割的方式就地更新；使用 `-` 則讀取標準輸入。版面旗標：`--indent-width 2`、`--line-width 80`、`--tabs`。將 `lint`/`check --check-format` 與 `--deny-warnings` 結合使用，即可強制執行格式規範（代碼 `F101`）。
* `duration`：在不算圖的情況下計算精確的時間軸長度。針對明確指定為無限期的動畫，會回報 `forever`（連同有限的前綴長度）。
* `inspect`：將原始碼相依項目、反映輸入（reflected inputs）、已解析的型別與符號、時間配置、驗證證據與診斷資訊匯出為 JSON。
* `render` / `pages` / `video` / `watch`：算繪單一影格（`--time`、`--frame` 或從 1 開始的 `--page`）、將每個簡報頁面算繪至輸出目錄（`pages --output DIR`）、匯出 H.264 MP4 視訊，或監控檔案系統變更並自動重新算繪。針對無限長度的場景，視訊匯出需要指定有限的 `--duration`。
* `profile`：在不進行點陣化或 PNG 編碼的情況下，測量準備階段與冷/暖影格通道的耗時。

桌面版安裝會透過 `ebi video` 或 `shrimply ebi video` 將 GPU 影格傳送至平台的 H.264 編碼器。另行建置的獨立執行檔則接受 `--ffmpeg PATH`，並將 RGBA 串流至指定的 FFmpeg 執行檔。

## 反映輸入覆寫

使用 `--set` 將具型別的 JSON 值傳遞給 `reflect(...)` 輸入。將此範例儲存為 `scene.ebi`。

```ebi
let seconds = reflect(2)
wait(seconds * 1s)
```

```console
$ shrimply ebi check scene.ebi --set scene.ebi::seconds=4
```

## 預設值、旗標與結束代碼

* 預設值：`1920×1080`、`30` FPS 與 `96` DPI（可使用 `--width`、`--height`、`--fps`、`--dpi` 覆寫）。
* `--progress` 會在 stderr 上輸出階段局部的 JSON 進度，且不會改變 stdout。
* `--warn-operations N` 與 `--warn-prepare-ms N` 可調整警告閾值（非執行上限）。
* 結束狀態：`0` 代表成功，`1` 代表驗證/求值錯誤或被 `--deny-warnings` 拒絕的警告，`2` 代表無效引數。
