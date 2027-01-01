# Web（實驗性）

Web 編輯器處於實驗階段，不建議用於實際工作。正式專案請使用原生版本。

## 系統需求

- 已啟用 WebGPU、WebCodecs 與硬體加速的桌面瀏覽器（例如 Chrome 或 Edge）。

## 在瀏覽器中開啟

開啟 [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/)（Tumbleweed）或 [dev.shrimply.pages.dev/editor](https://dev.shrimply.pages.dev/editor/)（Dev），無需安裝任何程式即可在瀏覽器中試用 Shrimply。

若要在多 GPU 系統上優先使用獨立 GPU 或整合式 GPU，請開啟 **設定 → 效能**，變更 WebGPU 電源偏好設定（高效能、瀏覽器預設或低耗電），然後重新載入分頁。

## 儲存專案

- **此瀏覽器**（預設）會將專案保存在目前的瀏覽器設定檔中，方便您日後造訪時再次開啟。清除網站資料會移除儲存於瀏覽器中的專案。
- **本機檔案**會在支援原生檔案存取的瀏覽器中讀寫磁碟上的 `.shrimp` 檔案。
- **專案伺服器**會在透過 **設定 → 伺服器 → 專案伺服器** 連線至[專案伺服器](../servers/project-server.md)時開啟共享專案。

選擇 **另存為** 以下載 `.shrimp` 備份複本至磁碟，並保留原始媒體檔案，以便在切換瀏覽器或電腦時重新連結。

## 僅限桌面版的功能

- 外部處理程序工具（[Blender](integrations/blender.md)、[Manim](integrations/manim.md)、[非自由編解碼器](integrations/nonfree-codecs.md)、[GitHub Copilot](integrations/copilot.md)、[CLI](cli.md) 以及 **移除靜音區段**）需要桌面版安裝。
- 瀏覽器的 WebCodecs 影片編碼器不會匯出透明影片軌（如需透明背景請使用 GIF 或 APNG，或在桌面版中匯出）。
