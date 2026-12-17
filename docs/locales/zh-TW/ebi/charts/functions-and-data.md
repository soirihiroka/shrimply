# 函式與資料

```ebi-demo-open
type WeatherDay = {
    date: String, precipitation: Number, temp_max: Number,
    temp_min: Number, wind: Number, weather: String
}
let url = "https://raw.githubusercontent.com/vega/vega/main/docs/data/seattle-weather.csv"
let days = read<List<WeatherDay>>(url)
let ax = NumberPlane(x_range=[-10, 20, 5], y_range=[-5, 40, 5], x_length=330pt, y_length=200pt)
let dates = days.map(fn (day: WeatherDay): String { return day.date })
let points = days.map(fn (day: WeatherDay): List<Number, 2> {
    return [day.temp_min, day.temp_max]
})
let years = [2012, 2013, 2014, 2015].map(fn (year: Number): Element {
    let start = dates.bisect_left("{year}-01-01")
    let end = dates.bisect_left("{year + 1}-01-01")
    return ax.scatter(points.slice(start=start, end=end), radius=1.5pt, fill=Color("blue2"))
})
<Plot axes={ax} edge_axes={true}/>
<Text text="Daily high (°C)" position={[-165pt, -116pt]} font_size={12pt}/>
<Text text="Daily low (°C)" position={[0pt, 125pt]} font_size={12pt}/>
for observations in years {
    observations.fade_in(duration=500ms)
}
wait(1200ms)
years.fade_out(duration=500ms)
```

`read<List<T>>(path)` 會從相對路徑或 URL 載入 CSV、JSON 或 YAML 記錄。（[資料集來源](https://vega.github.io/vega-datasets/datasets/seattle_weather/)。）

## 座標軸與 2D 繪圖

| 結構 | 繪製內容 |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | 笛卡兒座標軸、座標網格、極座標輔助線或複數平面（`[real, imag]`）。在 `Plot` 之外掛載時請呼叫 `.frame()`。 |
| `NumberLine`, `UnitInterval` | 單一水平座標軸。 |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | `y = f(x)`、`[x, y] = f(t)` 或以弧度表示的極座標 `r = f(theta)`（`0..1` 範圍內的 `progress` 與 `span` 可繪製部分參數／極座標曲線）。 |
| `ax.plot_implicit_curve(f, level=0)` | 隱式曲線 `f(x, y) = level`。 |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | 由 `[x, y]` 配對產生的折線、散佈點或長條。 |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | 至座標軸或至 `bounded_function` 的面積區域。 |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | 導函式、自下界起的積分或割線斜率三角形。 |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | 座標輔助線與標籤。 |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | 自原點出發的向量、2D 箭頭場或 2D 流線。 |

- `ax.c2p([x, y])` 與 `ax.p2c([px, py])` 可在資料座標與畫布點位之間轉換。
- 設定 `x_log_base` 或 `y_log_base` 以使用對數座標軸（正值範圍），並在 `Plot` 上設定 `edge_axes=true` 以將尺規置於左側與底部邊緣。

## 可變形網格與路徑

當 `progress` 從 `0` 移至 `1` 時，`ax.deform_grid(f)` 與 `ax.deform_path(f, points=..., closed=true)` 會依 `f([x, y]) -> [x2, y2]` 扭曲網格線或折線（彎曲較急時可調高 `samples=32`）：

```ebi-scene
../scenes/deform.ebi
```

## 比較多條軌跡

`ax.plot_line_collection(lines, colors=..., y_offset=...)` 可繪製多條 `[x, y]` 軌跡並選擇性加上垂直間距。`ax.scatter` 接受逐點的 `colors` 與 `radii` 清單（或單一 `fill` 與 `radius`）：

```ebi-scene
../scenes/dense.ebi
```

## 為資料製作動畫

將訊號傳入 `points`、`level`、`dx`、`x` 或 `bandwidth`（同時維持 `bins` 與 `samples` 等計數為整數），或繫結 `sig ax = Axes(x_range=[-extent, extent])` 來同步縮放座標軸與數列。對於取樣函式，傳入 `parameter=value` 可將即時的結尾 `Number` 引數轉傳給回呼函式：

```ebi-scene
../scenes/live_contour.ebi
```
