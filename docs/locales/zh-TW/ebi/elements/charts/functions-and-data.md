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

觀測資料會逐年淡入顯示。每個圓點對應 2012 年至 2015 年間西雅圖 1,461 筆每日氣象觀測中的最低溫與最高溫。[透過 Vega Datasets 取得的 NOAA 資料](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

`read<List<WeatherDay>>` 接受相對於專案的路徑或 HTTP(S) URL。
Ebi 會依據 URL 路徑的副檔名來選擇資料格式。有上限的記憶體快取會在熱重載之間重複使用已下載的內容；重新啟動工作階段則會重新擷取。
在瀏覽器中，若伺服器位於不同來源，則必須允許跨來源擷取。

| 使用 | 繪製內容 |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | 笛卡兒座標軸、直角網格、極座標導線或複數平面。呼叫 `frame()` 即可顯示。 |
| `NumberLine`, `UnitInterval` | 帶有標籤的單一水平座標軸。 |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | 函式、回傳 `[x, y]` 的函式，或以弧度角度表示半徑的函式。 |
| `ax.plot_implicit_curve(f)` | 等值集（例如 `x*x + y*y - 1 = 0`），預設為 `level=0`。 |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | 折線、標記點或長條。每組座標對皆為 `[x, y]`。 |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | 至座標軸或 `bounded_function` 之間的區域。 |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | 導數、從範圍下限端點算起的積分，或帶有垂直變化量與水平變化量的割線。 |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | 導線與註解。 |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | 從原點出發的箭頭、從向量場取樣的箭頭，或穿越該向量場的軌跡。 |

使用 `ax.c2p([x, y])` 可依據資料定位 Ebi 元素；反向轉換則使用 `ax.p2c([x, y])`。若為對數座標軸，請設定 `x_log_base` 或 `y_log_base` 並使用正數作為範圍端點。在複數平面上，請傳入 `[real, imaginary]`。

在 `Plot` 上設定 `edge_axes=true`，即可將尺規與刻度標籤置於左緣與下緣。網格會繪製於數列後方。

將訊號傳入 `ax.plot_line_graph` 或 `ax.scatter` 的 `points` 即可移動資料。對於函式圖表，請如[波動範例](../charts.md)所示，透過 `parameter=` 將第二個 `Number` 傳入回呼函式。取樣曲線與等高線會保留建構時計算的點位。你可以對產生的元素設定位置、旋轉、縮放或不透明度的動畫。
