# 曲线

```ebi-demo-open
let route = Curve(keys=[
    Keyframe(time=0s, value=-138pt, interpolation="linear"),
    Keyframe(time=1s, value=0pt),
    Keyframe(time=2s, value=138pt),
    Keyframe(time=3s, value=-138pt)
])
mut position_x = -138pt
let track = <Box w-300 h-4 rounded-full bg-dark3 x_align={Align.Center} y_align={Align.Center}/>
let marker = <Box w-34 h-34 rounded-full fill="green3" position={[position_x,0pt]} x_align={Align.Center} y_align={Align.Center}/>
track
marker
animate(position_x, curve=route)
```

将第一个关键帧的插值更改为 `"hold"`。圆点会停留在第一个位置，直到下一个关键帧。`"linear"` 以恒定速率移动，而 `"bezier"` 则会平滑缓动地经过各关键帧。

## 关键帧值

`Curve<T>` 将时间映射到数值标量或固定大小的数值列表。

```ebi-signature
curve.sample(time: Duration): T
curve.at(progress: Number): T
curve.duration(): Duration
```

`sample` 使用精确的时间戳；`at` 使用 0..1 之间的归一化进度。超出关键帧区间的值将保持最近端点的值。负时间会导致失败。

`animate` 接受搭配持续时间的 `to=`，或接受 `curve=`。使用曲线时，持续时间默认为最后一个时间戳；显式指定持续时间会重新调整其时间。`ease` 不能与 `curve` 组合使用。

## 关键帧参数

`Keyframe(time: Duration, value: T, ...)` 返回一条用于 `Curve(keys=[...])` 的记录。所有关键帧必须具有匹配的单位和列表长度。

| 参数 | 类型 / 默认值 | 含义 |
| --- | --- | --- |
| `time` | `Duration`；必填 | 时间戳；第一个关键帧为零，后续时间严格递增。 |
| `value` | 数值标量或固定大小的数值列表；必填 | 该关键帧处的值。 |
| `interpolation` | `"bezier"`（默认）、`"linear"`、`"hold"` | 该关键帧如何连接到下一个关键帧。 |
| `tangents` | `"auto_clamped"`（默认）、`"auto"`、`"manual"` | 带或不带过冲限制的自动手柄，或手动手柄。 |
| `handle_in` / `handle_out` | 可选 `{time: Duration, value: T}` | 相对于该关键帧的偏移量；入点时间为非正值，出点时间为非负值。 |

反射该关键帧列表即可在 Shrimply 中编辑。曲线允许 2–4096 个关键帧、最多 256 个通道以及 65,536 个关键帧/通道分量；有限持续时间最长为两小时。在每一段内，手柄必须保持有序。

## 几何路径

`Curve(points=[[0,0], [10,20], [30,20]])` 定义了一条不带时钟的路径。`at(progress)` 沿路径按距离采样；`direction(progress)` 返回其切线方向。通过对标量进度值设置动画，可以控制行进速度。带时间的 `sample`、`duration` 和 `animate(curve=...)` 需要使用关键帧。

将 2D 路径作为 `move_to` 的目标传入。其起点和终点会设置元素的起始和结束位置。每个点请使用两个 `pt` 坐标或两个百分比，且全程保持单位一致。

```ebi
let arc = Curve(points=[[-120pt, 80pt], [0pt, -75pt], [120pt, 80pt]])
marker.move_to(arc, duration=800ms)
```

几何路径默认使用线性计时并接受 `ease=`。关键帧路径使用其自身的时间戳和缓动手柄。设置 `duration=` 可重新调整其时间。
