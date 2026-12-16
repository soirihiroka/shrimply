# 变量

```ebi-demo-open
mut level = 0.25
let track_width = 252pt
sig bar_width = track_width * level
sig diameter = 32pt + 88pt * level
sig angle = 180deg * level

<Box flex-col items-center gap-12 x_align={Align.Center} y_align={Align.Center}>
    <Box width={track_width} h-120>
        <Box absolute width={diameter} height={diameter} rounded-full bg-green3
            position={[-25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
        <Box absolute w-84 h-54 rounded-6 bg-orange2 rotation={angle}
            position={[25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
    </Box>
    <Text font_size={36pt} font_weight={650} fill="light1">{level:.0%}</Text>
    <Box width={track_width} h-8 rounded-full bg-dark3>
        <Box absolute width={bar_width} h-full rounded-full bg-blue3
            x_align={Align.Start} y_align={Align.Center} />
    </Box>
</Box>

animate(level, to=0.9, duration=1.4s, ease="smootherstep")
animate(level, to=0.25, duration=1.4s, ease="smootherstep")
```

更改目标级别，即可看到圆形缩放、矩形旋转以及进度条同步更新。

## 绑定与响应式

Ebi 提供三种绑定形式：

- `let` 捕获当前时刻值的不可变快照。
- `mut` 创建可变输入，你可以重新赋值或使用 `animate(...)` 驱动其变化。
- `sig` 定义衍生自其他输入的响应式信号，每当这些输入发生变化时自动更新。

标准名称受到保护，遮蔽外层绑定会报错。

元素属性会保留实时表达式。当你需要快照而非实时依赖时，请使用 `let saved = level`。信号表达式必须是纯函数，且两个动画不能同时写入同一个 `mut` 输入。

要在函数中传递和返回实时信号，请参阅[信号参数与返回值](functions.md#signal-parameters-and-returns)。
关于关键帧信号动画，请参阅[曲线](types/curves.md)。

## 反射输入

`reflect(default, key=..., label=...)` 在模块作用域暴露一个带类型的运行时输入，以便在 Shrimply 的检查器、浏览器演练场或 [CLI](cli.md#reflected-input-overrides) 中调整数值：

```ebi-demo
let title = reflect("Opening titles")
let accent = reflect(Color("blue3"), key="palette.accent", label="Accent Color")
let max_lines: Option<Number> = reflect(None)
let opacity: Percent<0%, 100%, 5%> = reflect(50%)
let style = { fill=reflect(Color("light1")), radius=reflect(12pt) }
{title=title, colors=[accent, style.fill], max_lines=max_lines, opacity=opacity, style=style}
```

更改上方的标题、强调色或不透明度，即可看到记录同步更新。点击**重置**可恢复默认值。

### 有界数值与单位类型

`Percent<0%, 100%, 5%>` 依次声明包含边界的最小值、包含边界的最大值以及检查器控件步长。这三个参数均使用基础类型的单位——例如用 `Number<0.25, 3, 0.05>` 表示播放速度，或用 `Duration<0s, 2s, 50ms>` 表示延迟。在边界范围内的显式值（如 `53%`）依然有效，Ebi 会对默认值和覆盖值同时执行边界检查。

你可以按名称指定其中任意参数来独立设置。例如，`Length<step=1pt>` 保持长度无界，并将其检查器控件的增量设为 1 pt；`Length<12pt, step=1pt>` 则同时设置最小值。省略的边界与增量将使用基础类型的默认设置。

### 反射规则

- 默认键名为 `relative/file.ebi::variable_name`（外加嵌套字段路径，如 `style.fill`）。设置显式的 `key="..."` 可确保在变量重命名后已保存的覆盖值仍然稳定；重复的键名会导致错误。
- `reflect` 只能在模块顶层执行一次。在 `sig` 声明中，等号右侧只能写这个调用。请在另一个信号中进行计算。

### 在剪辑之间共享值

将 `reflect` 与 `let` 搭配使用可创建可编辑的常量。使用 `sig` 时还可以连接输入源。在顶层声明前加上 `export` 即可与其他剪辑共享该值。

```ebi
export let accent = reflect(Color("red"))
mut progress = 0
export sig wave = progress * 0.5
<Box w-100 h-100 fill={accent} opacity={wave}/>
animate(progress, to=1, duration=2s)
```

在 **Signals** 中选择同一序列内类型兼容的输入源。列表会排除形成循环的连接。选择 **Local** 可恢复本地值。
