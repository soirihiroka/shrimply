# 圖表

從建立圖表座標軸的 `Axes()` 或網格的 `NumberPlane()` 開始。相同的座標系統可用來定位曲線、標記、輔助線與標籤。這些視覺項目都是可配置與製作動畫的 Ebi 元素。

```ebi-demo-open
let ax = NumberPlane(x_range=[-6, 6, 2], y_range=[-2, 2, 1])
let amplitude = reflect(1)
fn wave(x: Number, phase: Number): Number {
    return amplitude * sin(x + phase)
}
mut phase = 0
<Plot axes={ax}>
    {ax.plot(wave, parameter=phase, fill=Color("blue2"))}
    {ax.scatter([[0, wave(0, phase)]], radius=4pt, fill=Color("orange3"))}
</Plot>
animate(phase, to=TAU, duration=3s, ease="linear")
```

調整 **Amplitude**，即可看見曲線與標記同步移動，因為它們的座標源自同一個訊號。移動 `Plot` 會一併移動其座標軸與所有子元素。每個數列也可以作為獨立元素掛載並製作動畫。除非另外指定 `x_range`，否則繪圖會採用 X 軸的範圍。對於座標軸而言，範圍中的第三個值是刻度間距；而在繪圖的取樣範圍中，它則用來控制取樣步距。諸如 `320pt` 的 Ebi 長度值可用來設定 `x_length` 與 `y_length`。

## 圖表指南

- <span id="plot-functions-data-and-annotations"></span>[函式與資料](charts/functions-and-data.md) 介紹座標軸、曲線、資料點與註記。
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[分布圖](charts/distributions.md) 介紹直方圖、密度估計與統計圖表。
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[3D 圖表](charts/3d-plots.md) 介紹 3D 軌跡、曲面、流場與向量場。
