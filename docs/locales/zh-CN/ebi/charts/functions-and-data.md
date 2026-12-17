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

`read<List<T>>(path)` 从相对路径或 URL 加载 CSV、JSON 或 YAML 记录。（[数据集来源](https://vega.github.io/vega-datasets/datasets/seattle_weather/)。）

## 坐标轴与 2D 绘图

| 结构 | 绘制内容 |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | 笛卡尔坐标轴、坐标网格、极坐标参考线或复平面（`[real, imag]`）。在 `Plot` 外部挂载时调用 `.frame()`。 |
| `NumberLine`, `UnitInterval` | 单条水平坐标轴。 |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | `y = f(x)`、`[x, y] = f(t)` 或弧度制极坐标 `r = f(theta)`（`0..1` 范围内的 `progress` 和 `span` 绘制部分参数/极坐标曲线）。 |
| `ax.plot_implicit_curve(f, level=0)` | 隐式曲线 `f(x, y) = level`。 |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | 由 `[x, y]` 点对生成的折线、散点或柱形。 |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | 到坐标轴或到 `bounded_function` 的面积区域。 |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | 导数曲线、从下界起的积分或割线斜率三角形。 |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | 坐标参考线和标签。 |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | 从原点出发的向量、2D 箭头场或 2D 流线。 |

- `ax.c2p([x, y])` 和 `ax.p2c([px, py])` 在数据坐标和画布点之间相互转换。
- 为对数坐标轴（正范围）设置 `x_log_base` 或 `y_log_base`，并在 `Plot` 上设置 `edge_axes=true` 以将标尺置于左侧和底部边缘。

## 可变形网格与路径

当 `progress` 从 `0` 移动到 `1` 时，`ax.deform_grid(f)` 和 `ax.deform_path(f, points=..., closed=true)` 按 `f([x, y]) -> [x2, y2]` 扭曲网格线或折线（弯曲较急时可增大 `samples=32`）：

```ebi-scene
../scenes/deform.ebi
```

## 比较多个轨迹

`ax.plot_line_collection(lines, colors=..., y_offset=...)` 绘制多条 `[x, y]` 轨迹并支持可选的垂直间距。`ax.scatter` 接受逐点的 `colors` 和 `radii` 列表（或单一的 `fill` 和 `radius`）：

```ebi-scene
../scenes/dense.ebi
```

## 为数据制作动画

将信号传入 `points`、`level`、`dx`、`x` 或 `bandwidth`（同时保持 `bins`、`samples` 等计数为整数），或绑定 `sig ax = Axes(x_range=[-extent, extent])` 以同步缩放坐标轴与数据系列。对于采样函数，传入 `parameter=value` 可向回调函数转发一个实时的末尾 `Number` 参数：

```ebi-scene
../scenes/live_contour.ebi
```
