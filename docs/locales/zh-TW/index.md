# Shrimply 文件

## 編輯器

<span id="run-shrimply"></span><span id="create-a-project"></span><span id="open-a-project"></span>
- [安裝](editor/install.md)：在 [Linux](editor/linux.md) 上透過 Flatpak、在 [macOS](editor/macos.md) 上透過 Homebrew、在 [Windows](editor/windows.md) 上透過 WinGet、在 [Android](editor/android.md) 上透過 Obtainium 安裝，或於 [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) 試用實驗性的 [Web](editor/web.md) 版本（不建議用於實際工作）。
- [工作區](editor/index.md)：預覽、屬性檢視器、媒體庫、依情境切換的示波器與音訊位準監測。
- [媒體](editor/media.md)：支援的格式、MKV/WebM 重新封裝、Krita、Ebi、3D 片段與字幕。
- <span id="build-a-timeline"></span>[時間軸](editor/timeline.md)：軌道、工具列、拖曳模式、節拍吸附、錄製與快捷鍵預設組。
- [轉場](editor/transitions.md)：頂部條狀控點、剪輯接縫、取消連結的動態剪輯與來源 A/B 預覽。
- [修改器](editor/effects.md)：向量與點陣階段、遮罩、快取烘焙、關鍵影格與繪製工具。
- <span id="save-and-export"></span>[匯出](editor/export.md)、[時間軸交換](editor/interchange.md)、[整合功能](editor/integrations.md)（包含[本機 AI](editor/integrations/local-ai.md) 與 [Google AI](editor/integrations/google-ai.md)）以及 [CLI](editor/cli.md)。

## Ebi

Ebi（Expression-based Interpreter）是 Shrimply 用於程式化動態圖像與屬性運算式的語言。

- [快速入門](ebi/quickstart.md)與[語法](ebi/syntax.md)：[變數](ebi/variables.md)、[函式](ebi/functions.md)與[資料型別](ebi/types.md)。
- [版面配置](ebi/layout.md)：彈性容器、樣式工具、捲動、[文字](ebi/layout/text.md)、[程式碼](ebi/code.md)與[數學公式](ebi/layout/tex.md)。
- [色彩與漸層](ebi/graphics.md)：感知色彩混合、線性漸層、[材質與效果](ebi/graphics/materials-and-effects.md)、[貼圖](ebi/graphics/textures.md)與[著色器](ebi/graphics/shaders.md)。
- [元素](ebi/elements.md)與[圖表](ebi/charts.md)：路徑、圖示、圖片、影片、2D 與 3D 攝影機以及繪圖。
- [動畫](ebi/animation.md)、[屬性運算式](ebi/expressions.md)、[Ebi CLI](ebi/cli.md) 與[編輯器設定](ebi/editor-setup.md)。

## 伺服器

- [伺服器](servers/index.md)：何時執行協作伺服器或推論伺服器。
- [專案伺服器](servers/project-server.md)：共享專案、修訂歷史記錄、同步媒體與即時擷取轉發。
- [運算伺服器](servers/compute-server.md)：語音辨識、OCR、SAM 2 影像分割、3D 攝影機追蹤與影片生成。

## 專案

[參與貢獻](contributing.md) · [授權條款](licenses.md)
