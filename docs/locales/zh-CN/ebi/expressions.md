# 属性表达式

使用检查器属性旁边的代码按钮，即可通过 [Ebi](syntax.md) 驱动该属性。表达式会接收该属性的常规值或关键帧 `value`，并在当前片段时间进行求值；最终的表达式结果将作为新值。

```ebi
value + sin(t)
```

若要在桌面端编辑表达式时使用行内 AI 补全，请参阅 [GitHub Copilot 集成](../editor/integrations/copilot.md)。

## 编写表达式

当脚本存在分支时，请使用 `return`。条件周围的圆括号是可选的：

```ebi
if t < 1s {
    return value
} else if t < 2s {
    return value * 2
}
value * 3
```

使用 `condition ? yes : no` 选择一个值；仅会执行被选中的分支：

```ebi
t < 1 ? 0 : 100
```

属性表达式支持数学运算、列表、带类型的函数、局部变量以及[共享值](variables.md#sharing-values-between-clips)。构建场景、调度动画、读取资源和导入模块需要使用 [Ebi 场景](elements.md)。

例如，将此表达式添加到 **Position**。在 **Signals** 中，将 **Gain** 设为所需距离，并为 **Level source** 选择诸如 `wave` 这样的数值导出项。使用本地默认值时，片段会向右移动 25 像素。其他表达式和场景可以将 `offset` 用作来源。

```ebi
sig level = reflect(0.25)
let gain = reflect(100)
export sig offset = level * gain
value + [offset, 0]
```

如果要在不修改带关键帧的数值属性的前提下将其共享出去，请在第一行写 `export sig amount = value`，在最后一行写 `value`。

## 属性值

* 数值会公开 `value` 和 `x`。
* 二维和三维向量会将 `value` 公开为固定长度的数值列表，并提供 `x`、`y` 以及（对于三维）`z`。请返回相同长度的列表。
* 颜色会公开一个 `Color` 对象以及范围在 `0..1` 的通道 `r`、`g`、`b` 和 `a`。请返回 Ebi 颜色，例如 `Rgb(r, g, b, alpha=0.5)` 或 `Hsv(120deg, 0.8, 1)`。
* 布尔值和文本分别返回 `Bool` 和 `String`。对于离散选项，请以字符串形式返回其选项键。

将向量直接添加到动画位置：

```ebi
value + [0, sin(t * 4) * 20]
```

## 项目值与时间

* `t` 是片段的表达式时间（`time` 和 `local_t` 为其别名）。这些值以及 `duration` 使用 Ebi 的精确 `Duration` 类型，当作为 `Number` 使用时会转换为秒。
* `fps` 是使用精确 `Rate` 类型的有效帧率；将时长乘以 `fps` 即可得到帧数。
* `canvas_width` 和 `canvas_height` 提供项目画布尺寸。`media_width` 和 `media_height`（别名为 `source_width` / `source_height`）提供源媒体尺寸，若无则回退为画布尺寸。
* `seed` 是当前项和时间对应的确定性整数。

`frame_index(t, fps)` 返回包含该时间点的帧索引。`timecode(frame, fps, drop_frame=false)` 将非负帧格式化为 SMPTE 时间码，`timecode_parts` 则返回 `{hours, minutes, seconds, frames}`：

```ebi
timecode(frame_index(t, fps), fps, drop_frame=true)
```

## 数学与音频

`sin`、`cos` 和 `tan` 接受弧度或角度值（例如 `45deg`）。`lerp(a, b, progress)` 对数值或长度匹配的数值列表进行插值。`trunc` 会舍弃数值的小数部分。

`random()` 返回 `[-1, 1)` 范围内的确定性采样值。`shake()` 在当前时间生成平滑噪声——传入无量纲相位以控制其速率，并为独立轴传入不同的种子：

```ebi
let phase = t * 8
value + [shake(phase, 0), shake(phase, 1)] * 12
```

`vol()` 返回 `0..1` 范围内完整混音的当前峰值振幅。`vol([0, 2])` 可选择从零开始编号的音频轨道。`mouth()` 和 `mouth([0, 2])` 遵循相同的轨道选择规则；请参阅 [口型同步](lip-sync.md)。

## 错误

当表达式为空、被禁用、执行失败或返回错误类型时，Shrimply 会回退到该属性的常规值或关键帧值。
