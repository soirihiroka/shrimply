# 圖表

使用 `Axes()` 或 `NumberPlane()` 建立座標系統，再將曲線、散佈圖、分布圖、熱圖或 3D 曲面作為 Ebi 元素掛載其中。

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

在 `[min, max, step]` 範圍中，`step` 用來設定座標軸上的刻度間距，以及繪製函式時的取樣間距。`x_length` 與 `y_length` 接受諸如 `320pt` 等長度值。

## 共用比例尺、類別與日期

透過 `Grid(spans=...)` 與共用的 `Axis`，在多個面板之間共用 `LinearScale`、`CategoryScale` 或 `DateTimeScale` 實例，讓數值準確對齊：

```ebi-scene
scenes/scales.ebi
```

- `scale_input(scale, text)` 會將類別或時間戳記字串轉換為數值資料座標；`scale_value(scale, value)` 則將資料值對應到點位座標。
- `CategoryScale(domain=["North", "South"], range=[-72pt, 72pt])` 會將類別置中排列於自 `0` 開始的等寬區段中。
- `DateTimeScale` 接受 `YYYY-MM-DD` 日期或 UTC 的 RFC 3339 時間戳記；可在 `Axis` 上以 `format="%Y-%m-%d"` 或 `"%H:%M:%S%.3f"` 格式化刻度。

## 熱圖與等高線

`Heatmap`、`ContourPlot`、`Histogram2D` 與 `Hexbin` 透過 `ColorScale`（`palette`：`"viridis"`、`"plasma"`、`"inferno"`、`"magma"`、`"turbo"`、`"coolwarm"` 或 `"gray"`；`normalization`：`"linear"` 或 `"log"`）以及可選的 `ColorBar` 對應二維資料（`color_value(scale, value)` 可直接取樣顏色）：

```ebi-scene
scenes/heatmap.ebi
```

| 圖表 | 輸入資料 |
| --- | --- |
| `Heatmap` | 由數值列構成的矩形矩陣（每一格一個數值）。 |
| `ContourPlot` | 帶有遞增 `levels` 的 2×2 以上取樣網格（`filled=true` 會填滿色帶）。 |
| `Histogram2D` | 依 `bins=[columns, rows]` 分箱的 `{x, y}` 記錄。 |
| `Hexbin` | 依雙偏移六角網格分箱的 `{x, y}` 記錄。 |

## 圖表指南

- <span id="plot-functions-data-and-annotations"></span>[函式與資料](charts/functions-and-data.md)：2D 座標軸、曲線、可變形網格、多軌跡繪圖與即時訊號。
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[分布與數列](charts/distributions.md)：直方圖、密度估計、盒鬚圖／小提琴圖與多數列圖表。
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[3D 圖表與場](charts/3d-plots.md)：`ThreeDAxes`、曲面、流線與向量場。
