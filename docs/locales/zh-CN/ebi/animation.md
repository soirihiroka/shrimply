# 动画

Ebi 在时间维度上布局动画，方式类似于 [Box](elements/box.md) 在空间维度上布局元素。`Animation` 会调度其子元素。它的 `gap`、`padding` 和 `margin` 接受诸如 `250ms` 之类的时长，而形状的位置仍然使用点或百分比。

```ebi-demo-open
fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} font_weight={650} fill="light1" position={[x, 37%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let rise = [0%, -44%]
let fall = [0%, 44%]

fn bob(item: Element, leg: Duration): Animation {
    return <Animation flow="sequence">
        {item.shift(rise, duration=leg, ease="smootherstep")}
        {item.shift(fall, duration=leg, ease="smootherstep")}
    </Animation>
}

fn square(x: Percent, color: Color): Element {
    return <Box w-32 h-32 rounded-6 fill={color} position={[x, 16%]}
        x_align={Align.Center} y_align={Align.Center} />
}

let blue = square(-33%, Color("blue3"))
let violet = square(-11%, Color("purple3"))
let orange = square(11%, Color("orange2"))
let green = square(33%, Color("green3"))

<Animation>
    {caption(-33%, "Parallel")}
    {caption(-11%, "Sequence")}
    {caption(11%, "Offset")}
    {caption(33%, "Repeat")}
    {blue}{violet}{orange}{green}
</Animation>

<Animation duration={3s}>
    <Animation flow="parallel">
        {bob(blue, 950ms)}
        {blue.rotate_to(180deg, duration=1.9s, ease="linear")}
    </Animation>
    <Animation flow="sequence" padding={150ms} gap={180ms}>
        {violet.shift(rise, duration=650ms, ease="smootherstep")}
        <Animation margin_start={150ms}>
            {violet.rotate_to(180deg, duration=650ms, ease="linear")}
        </Animation>
        {violet.shift(fall, duration=650ms, ease="smootherstep")}
    </Animation>
    <Animation position_mode="absolute" offset={750ms}>
        {bob(orange, 650ms)}
    </Animation>
    {bob(green, 350ms).repeat(4)}
</Animation>
```

蓝色和紫色正方形具有独立的移动和旋转动作。蓝色正方形在上下浮动的同时旋转。紫色正方形先上升，停顿一段相当于间距加上旋转前置外边距的时间，原地旋转，然后再落回原位。橙色正方形从 `750ms` 开始，绿色正方形运行四个短周期。可以尝试将紫色正方形的 `gap` 改为 `0ms`，或将橙色正方形的 `offset` 改为 `1s`。

## 流与间距

| 控制项 | 对时间轴的影响 |
| --- | --- |
| `flow="parallel"` | 默认情况下，子元素同时运行，各自拥有独立的时长。自动计算尺寸的组取流内最长跨度加上自身的内边距。 |
| `flow="sequence"` | 子元素按顺序播放。顶层动画语句同样按顺序播放。 |
| `gap` | 在序列中相邻的子元素之间插入间隔时间。 |
| `padding`、`padding_start`、`padding_end` | 在组的开头和结尾预留时间。`padding` 同时设置两端，而指定单侧的属性可以覆盖它。 |
| `margin`、`margin_start`、`margin_end` | 在父级流中为子元素周围预留时间。`margin` 同时设置两端。 |
| `wait(500ms)` | 作为子元素或顶层语句添加显式停顿。 |

将这两种流嵌套使用，即可在一个并行组内构建独立序列。在示例中，蓝色正方形的上升与下降动作构成一个序列，而其旋转动作则与该序列并行运行。

## 在固定时长内对齐动作

为组设置 `duration` 以赋予其时间窗口。使用 `justify` 在扣除内边距、间距和外边距后，分配该窗口内的剩余时间。下方每个正方形都具有相同的上升、返回动作以及三秒的时间窗口。

```ebi-demo-open
type Alignment = "start" | "center" | "end" | "between" | "around" | "evenly"

fn compare(x: Percent, mode: Alignment): Animation {
    let tile = <Box w-22 h-22 rounded-5 bg-blue3 position={[x, 20%]}
        x_align={Align.Center} y_align={Align.Center} />
    return <Animation>
        <Text font_size={10pt} fill="light1" position={[x, 39%]}
            x_align={Align.Center} y_align={Align.Center}>{mode}</Text>
        {tile}
        <Animation flow="sequence" duration={3s} justify={mode}>
            {tile.shift([0%, -50%], duration=550ms, ease="smootherstep")}
            {tile.shift([0%, 50%], duration=550ms, ease="smootherstep")}
        </Animation>
    </Animation>
}

<Animation>
    {compare(-40%, "start")}
    {compare(-24%, "center")}
    {compare(-8%, "end")}
    {compare(8%, "between")}
    {compare(24%, "around")}
    {compare(40%, "evenly")}
</Animation>
```

- `start`、`center` 和 `end` 将整个序列作为一个整体进行对齐放置。在并行流中，`center` 和 `end` 会将每个子元素分别相对于时间窗口对齐。
- `between` 将所有剩余时间放在动作之间，因此该正方形在顶部停留的时间最长。
- `around` 为外侧边缘分配动作之间空隙一半的剩余时间。`evenly` 为每处空隙分配相同的份额。

## 组的尺寸、偏移与裁剪

| 控制项 | 对时间轴的影响 |
| --- | --- |
| `duration="auto"` | 默认值。根据组内处于流中的子元素计算时长。 |
| `duration="match_parent"` | 使用受约束的父级在扣除内边距和子元素外边距后的内容时长。请为父级指定固定时长，或由其上级父级解析得到的时长。 |
| `offset` | 使子元素相对于其计划开始时间提前或推迟。相对定位的子元素会在序列中保留其原有的占位。 |
| `position_mode="absolute"` | 从父级内容的起始位置开始放置子元素，并加上其偏移量和前置外边距。它在父级流中不占用任何时间。 |
| `overflow="hidden"` | 默认值。将子动作裁剪到组的时间窗口内。被裁剪的移动动作会保持在边界处达到的值。 |
| `overflow="visible"` | 允许子元素在任何外层时间限制范围内，继续运行并超出组的时间窗口。 |

蓝色正方形占用整个带内边距的窗口完成上升和下降。紫色正方形的上升在其序列中提前了 `250ms` 开始，而其返回动作仍保留原定的开始时间。橙色正方形在所属组结束时会在下落半途定格。绿色正方形则能完整完成相同的移动，因为其所属组允许溢出。

```ebi-demo-open
fn marker(x: Percent, color: Color): Element {
    return <Box w-30 h-30 rounded-6 fill={color} position={[x, 18%]}
        x_align={Align.Center} y_align={Align.Center} />
}

fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} fill="light1" position={[x, 39%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let blue = marker(-33%, Color("blue3"))
let purple = marker(-11%, Color("purple3"))
let orange = marker(11%, Color("orange2"))
let green = marker(33%, Color("green3"))
let rise = [0%, -46%]
let fall = [0%, 46%]

fn round_trip(item: Element, clipping: "hidden" | "visible"): Animation {
    return <Animation flow="sequence" duration={1.5s} overflow={clipping}>
        {item.shift(rise, duration=1s, ease="linear")}
        {item.shift(fall, duration=1s, ease="linear")}
    </Animation>
}

<Animation>
    {caption(-33%, "Fill time")}
    {caption(-11%, "Start early")}
    {caption(11%, "Clip")}
    {caption(33%, "Overflow")}
    {blue}{purple}{orange}{green}
</Animation>

<Animation duration={3s} padding={250ms}>
    <Animation duration="match_parent" target={blue}>
        <MoveTo to={Curve(points=[[-33%, 18%], [-33%, -28%], [-33%, 18%]])}
            duration="match_parent" ease="linear" />
    </Animation>
    <Animation flow="sequence" padding_start={250ms} gap={150ms}>
        <Animation offset={-250ms}>
            {purple.shift(rise, duration=750ms, ease="linear")}
        </Animation>
        {purple.shift(fall, duration=750ms, ease="linear")}
    </Animation>
    {round_trip(orange, "hidden")}
    {round_trip(green, "visible")}
</Animation>
```

## 复用与重复动画方案

将 `Animation` 赋值给变量或从函数返回，然后放置在需要播放的位置。示例中的 `bob` 返回一个序列。`bob(green, 350ms).repeat(4)` 会与其他对象并行播放四次该序列。对于持续运行的正时长有限周期，可使用 `.repeat(forever)`。固定的外层时间窗口可以裁剪无限循环。使用 `wait(forever)` 可无限期保持当前帧。

## 动画方法

可在单个元素或元素列表上调用这些方法。动作会在开始时显示其目标对象。若要提前显示视觉元素，请直接将其名称或 XML 放在脚本中，或作为 `Animation` 的子元素。根据需要设置 `duration` 和 `ease`。默认时长为 `300ms`。位移动画默认使用 `"spring"`，而淡入淡出、填充和显现动画默认使用 `"smootherstep"`。

| 方法 | 效果 |
| --- | --- |
| `move_to([x, y])`、`shift([dx, dy])` | 设置位置或添加偏移量。可使用长度值或百分比。 |
| `rotate_to(angle)`、`scale_to(number)` | 旋转或缩放。`Box` 会绕其解析后布局矩形的中心旋转。 |
| `fill_to(color)` | 更改填充颜色。 |
| `fade_in()`、`fade_out()` | 对不透明度进行动画处理。 |
| `create()`、`uncreate()` | 绘制或擦除矢量轮廓。 |
| `write()`、`unwrite()` | 描边并填充，或擦除轮廓。 |
| `grow_from_center()`、`shrink_to_center()` | 缩放固定尺寸、居中且未旋转的元素。 |
| `expand_x(origin=50%)`、`stretch_x_to(number, origin=50%)` | 从指定原点水平显现或水平缩放。 |
| `ripple()` | 在 Box 上播放[按压波纹](elements/box.md#ripple-effects)效果。默认时长为 `825ms`。 |

使用 `animate(input, to=value, duration=1s)` 更改[可变变量](variables.md)。传入 `curve=` 可通过[关键帧](types/curves.md)进行动画插值。

## 视觉检查

使用 `assert(inside_canvas(card), at=1s)` 来捕获超出画布的元素。其他空间关系包括 `above`、`below`、`left_of`、`right_of`、`contains`、`overlaps`、`disjoint` 和 `touches`。例如，`always(one.above(two))` 会测试整个动画过程。
