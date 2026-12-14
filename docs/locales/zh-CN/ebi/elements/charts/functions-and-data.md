# 函数与数据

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

观测数据按年份逐年淡入显示。每个圆点对应 2012 年至 2015 年间西雅图 1,461 条天气观测记录中某一天的最低气温与最高气温。[通过 Vega Datasets 获取的 NOAA 数据](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

`read<List<WeatherDay>>` 接受相对于项目的路径或 HTTP(S) URL。Ebi 会根据 URL 的路径扩展名来选择数据格式。有界内存缓存会在热重载期间复用已下载的数据；重启会话则会重新拉取。在浏览器中，如果数据位于不同源，服务器必须允许跨域请求。

| 使用 | 绘制内容 |
| --- | --- |
| `Axes`、`NumberPlane`、`PolarPlane`、`ComplexPlane` | 笛卡尔坐标轴、直角网格、极坐标辅助线或复平面。调用 `frame()` 即可显示。 |
| `NumberLine`、`UnitInterval` | 单条带刻度和标签的水平数轴。 |
| `ax.plot(f)`、`ax.plot_parametric_curve(f)`、`ax.plot_polar_graph(f)` | 函数曲线、返回 `[x, y]` 的参数曲线，或以弧度角为自变量的极坐标曲线。 |
| `ax.plot_implicit_curve(f)` | 隐式等值线（例如 `x*x + y*y - 1 = 0`），默认 `level=0`。 |
| `ax.plot_line_graph(points)`、`ax.scatter(points)`、`ax.bar(points)`、`BarChart(values)` | 折线、散点标记或柱状图。每个坐标对格式为 `[x, y]`。 |
| `ax.get_area(f)`、`ax.get_riemann_rectangles(f)` | 曲线到坐标轴或到 `bounded_function` 之间的区域面积（或黎曼矩形）。 |
| `ax.plot_derivative_graph(f)`、`ax.plot_antiderivative_graph(f)`、`ax.get_secant_slope_group(f, x=1)` | 导数曲线、从范围下限端点开始的积分曲线，或带垂直增量与水平增量的割线斜率组。 |
| `ax.get_lines_to_point(point)`、`ax.get_graph_label(f, text="f", x=1)`、`ax.get_axis_labels()` | 辅助线与标注。 |
| `ax.get_vector(point)`、`ax.vector_field(f)`、`ax.streamlines(f)` | 从原点出发的向量箭头、从向量场采样的箭头，或穿过该向量场的流线轨迹。 |

使用 `ax.c2p([x, y])` 根据数据坐标定位 Ebi 元素，使用 `ax.p2c([x, y])` 进行逆向转换。对于对数坐标轴，请设置 `x_log_base` 或 `y_log_base`，并使用正数作为范围端点。在复平面上，传入 `[real, imaginary]`。

在 `Plot` 上设置 `edge_axes=true`，可将标尺和刻度标签放置在左边缘与底边缘。网格线会绘制在数据系列下方。

向 `ax.plot_line_graph` 或 `ax.scatter` 的 `points` 传入信号（signal）即可动态移动数据。对于函数图，可通过 `parameter=` 向回调函数传入第二个 `Number` 参数，如[波形示例](../charts.md)所示。采样曲线和等高线会保留在构造时计算出的点。你可以对生成元素的位置、旋转、缩放或不透明度制作动画。
