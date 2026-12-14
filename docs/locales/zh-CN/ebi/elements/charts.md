# 图表

使用 `Axes()` 创建坐标图，或使用 `NumberPlane()` 创建坐标网格。相同的坐标系可用于定位曲线、标记、参考线和标签。这些视觉组件都是你可以定位并制作动画的 Ebi 元素。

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

调整 **Amplitude**，可以看到曲线和标记一同移动，因为它们的坐标派生自同一个信号。移动 `Plot` 会同时移动其坐标轴和所有子元素。每个数据系列也可以作为独立元素挂载并制作动画。除非单独指定 `x_range`，否则绘图默认使用 X 轴的范围。对于坐标轴，范围中的第三个值是刻度步长；而在绘图的采样范围中，它控制采样步长。诸如 `320pt` 的 Ebi 长度值用于设置 `x_length` 和 `y_length`。

## 图表指南

- <span id="plot-functions-data-and-annotations"></span>[函数与数据](charts/functions-and-data.md)介绍坐标轴、曲线、数据点与标注。
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[分布图](charts/distributions.md)介绍直方图、密度估计与统计图表。
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[3D 图表](charts/3d-plots.md)介绍 3D 轨迹、曲面、流场与向量场。
