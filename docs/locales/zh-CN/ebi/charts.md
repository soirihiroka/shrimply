# 图表

使用 `Axes()` 或 `NumberPlane()` 构建坐标系，然后将曲线、散点图、分布图、热力图或 3D 曲面作为 Ebi 元素挂载其中。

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

在 `[min, max, step]` 范围中，`step` 用于设置坐标轴上的刻度间距以及绘图函数的采样间距。`x_length` 和 `y_length` 接受诸如 `320pt` 这样的长度值。

## 共享比例尺、类别与日期

通过 `Grid(spans=...)` 和共享的 `Axis`，在多个面板之间共享 `LinearScale`、`CategoryScale` 或 `DateTimeScale` 实例，使数值严格对齐：

```ebi-scene
scenes/scales.ebi
```

- `scale_input(scale, text)` 将类别或时间戳字符串转换为数值数据坐标；`scale_value(scale, value)` 将数据值映射为点位坐标。
- `CategoryScale(domain=["North", "South"], range=[-72pt, 72pt])` 将类别居中排列在从 `0` 开始的等宽区间内。
- `DateTimeScale` 接受 `YYYY-MM-DD` 日期或 UTC 时区的 RFC 3339 时间戳；在 `Axis` 上使用 `format="%Y-%m-%d"` 或 `"%H:%M:%S%.3f"` 格式化刻度。

## 热力图与等高线

`Heatmap`、`ContourPlot`、`Histogram2D` 和 `Hexbin` 通过 `ColorScale`（`palette`：`"viridis"`、`"plasma"`、`"inferno"`、`"magma"`、`"turbo"`、`"coolwarm"` 或 `"gray"`；`normalization`：`"linear"` 或 `"log"`）以及可选的 `ColorBar` 映射二维数据（`color_value(scale, value)` 可直接采样颜色）：

```ebi-scene
scenes/heatmap.ebi
```

| 图表 | 输入数据 |
| --- | --- |
| `Heatmap` | 由数值行构成的矩形矩阵（每个单元格一个值）。 |
| `ContourPlot` | 带有递增 `levels` 的 2×2 及以上采样网格（`filled=true` 填充等高带）。 |
| `Histogram2D` | 按 `bins=[columns, rows]` 分箱的 `{x, y}` 记录。 |
| `Hexbin` | 按双偏移六边形网格分箱的 `{x, y}` 记录。 |

## 图表指南

- <span id="plot-functions-data-and-annotations"></span>[函数与数据](charts/functions-and-data.md)：2D 坐标轴、曲线、可变形网格、多轨迹绘图与实时信号。
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[分布与数据系列](charts/distributions.md)：直方图、密度估计、箱线图/小提琴图与多系列图表。
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[3D 图表与场](charts/3d-plots.md)：`ThreeDAxes`、曲面、流线与向量场。
