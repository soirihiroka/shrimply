# 元件

視覺元件可作為函式或 [XML 標籤](syntax.md#xml-tag-syntax)呼叫，
繫結至[訊號](variables.md)，並使用[動畫](animation.md)排程。

- [形狀與圖示](elements/shapes.md)：`Path` 直線與圓弧、部分筆畫軌跡、`TracedPath` 運動軌跡以及內建 `Icon` 目錄。
- [圖片與影片](elements/media.md)：`<Image>` 點陣圖、SVG 與紋理、選擇性 SVG `part`/`exclude` 圖層、`<Video>` 影片片段，以及 `<QrCode>` QR Code。
- [2D 與 3D 場景](elements/scenes.md)：`Scene2D` / `Camera2D` 與 `Scene3D` / `Camera3D`、3D 立體圖形與網格，以及螢幕空間標籤投影。

相關指南：

- [Box 與版面配置](layout.md)：彈性容器、樣式工具、捲動、附著項目、[文字與字型](layout/text.md)、[程式碼](code.md)與[數學公式（TeX）](layout/tex.md)。
- [顏色與漸層](graphics.md)：色彩空間、漸層、[材質與特效](graphics/materials-and-effects.md)、[紋理](graphics/textures.md)與 [GPU 著色器](graphics/shaders.md)。
- [圖表與繪圖](charts.md)：2D 與 3D 座標軸、函式繪圖、分佈圖、熱圖，以及向量場或流線場。
