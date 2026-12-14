# 函数

为函数指定带类型的参数和返回类型，然后通过名称或 [XML 标签语法](syntax.md#xml-tag-syntax)进行调用。

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

泛型函数支持类型参数默认值（`<T = Data>`）和约束（`<T: Numeric>`）。你可以按声明顺序传递类型实参，也可以按名称指定，例如 `choose<Right = String>(...)`。位置实参须放在具名实参之前。省略的类型实参仍可通过类型推断确定，或使用其声明的默认值。泛型类型别名同样支持具名实参。

## 纯函数与能力

函数默认是纯函数：它们可以读取自身参数、外部不可变的 `let` 值以及纯辅助函数，也可以修改局部临时变量。若要读写外部状态、接收实时信号或执行外部读取，必须在声明上显式标明所需能力：

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` 允许使用可变参数并执行可观察的写入操作。
- `sig` 允许使用实时信号参数和信号返回值。
- `ref` 允许读取外部可变状态/信号状态或外部资源。

能力属于函数类型的一部分（例如 `fn (value: Number): Number` 或 `fn<ref> (): Number`），调用方必须具备并允许其所调用函数所需的全部能力。布尔断言 `assert(condition, message=...)` 与只读数据查询均属于纯操作。

## 信号参数与返回值

普通参数会在调用时对当前值进行采样。使用 `sig` 标记参数与返回类型（并为函数声明 `<sig>` 能力），即可让值保持实时更新：

```ebi
fn<sig> twice(sig value: Number): sig Number {
    return value * 2
}

mut count = 1
sig doubled = twice(count)
let saved = doubled
count = 2
assert(doubled == 4)
assert(saved == 2)
```

`sig` 参数也接受常量。写作 `: sig List<Number>` 可返回一个实时列表。

## 匿名函数

匿名函数使用相同的带类型参数与返回值语法，并会捕获词法作用域中的绑定：

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## 部分应用

向单子句函数传入一个或多个具名实参，同时至少保留一个必需参数未提供，即可创建一个面向其余参数的新函数。Ebi 会立即对已绑定的实参进行类型检查。一旦所有必需参数都已提供，Ebi 就会调用该函数，并使用默认值填充所有省略的可选参数。

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

普通的已绑定实参会在创建偏函数时进行采样，而已绑定的 `sig` 参数则会保持实时更新。偏函数可以作为参数传递、作为返回值返回、存储在记录或列表中，或传递给 [GPU 函数](#gpu-functions)。

## 带守卫的函数子句

函数可以声明多个互斥子句，并通过字符串字面量或数值细化条件进行选择：

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int` 是 `Number` 的整数细化类型。比较运算要求单位匹配（例如 `Duration <= 1s`）。各子句的定义域必须在编译期可证明互不重叠——重叠的子句会直接导致编译错误，而不会按源码顺序择一匹配。

## 函数文档

在函数声明正上方连续编写 `#` 或 `##` 注释行，即可为该函数撰写文档。语言服务器会在悬停提示、自动补全和签名帮助中渲染这段 Markdown 摘要。使用 `@param` 描述参数，使用 `@returns` 描述返回值，使用 `@example` 给出示例：

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

在各重载子句上方分别编写文档注释，即可独立说明每个子句。

## GPU 函数

接收 `ctx: ShaderContext` 并返回 `Color` 的 Ebi 函数，可通过 `ShaderTexture` 或 `Material.shader` 在 GPU 上逐纹素运行。使用[部分应用](#partial-application)按名称绑定 uniform 与实时 `sig` 参数：

```ebi-demo-open
fn<sig> rings(ctx: ShaderContext, sig phase: Number, shadow: Color, tint: Color): Color {
    let x = ctx.aspect * (2 * ctx.u - 1) - 0.26 * cos(phase)
    let y = 2 * ctx.v - 1 - 0.26 * sin(phase)
    let distance = hypot(x, y)
    let wave = 0.5 + 0.5 * cos(20 * distance - 3 * phase)
    let glow = wave * wave / (1 + 1.15 * distance * distance)
    return Rgb(
        lerp(shadow.to_rgb().red, tint.to_rgb().red, glow),
        lerp(shadow.to_rgb().green, tint.to_rgb().green, glow),
        lerp(shadow.to_rgb().blue, tint.to_rgb().blue, glow),
    )
}

fn<sig> plasma(ctx: ShaderContext, sig phase: Number): Color {
    let x = ctx.aspect * (2 * ctx.u - 1)
    let y = 2 * ctx.v - 1
    let flow_x = x + 0.38 * sin(2 * y + 0.95 * cos(3 * x + phase))
    let flow_y = y + 0.33 * cos(2.4 * x - 0.95 * sin(3 * y - phase))
    let current = sin(3.8 * flow_x + 2.6 * flow_y + 1.4 * sin(2.7 * flow_y - phase))
    let shear = cos(1.7 * flow_x - 4.6 * flow_y + 1.2 * sin(2.1 * flow_x + phase))
    let seam = sin(4.5 * flow_y + 2.4 * flow_x + 1.6 * current)
    let glow = 0.5 + 0.24 * current + 0.18 * shear + 0.08 * seam
    let rim = 1 - abs(seam)
    let hue = TAU * (0.56 + 0.89 * glow - 0.21 * shear)
    let highlight = glow * glow * (0.6 * glow + 0.18 * rim * rim)
    let chroma = 0.5 * glow * (1 - highlight)
    return Rgb(
        highlight + chroma * (1 + cos(hue)),
        highlight + chroma * (1 + cos(hue - TAU / 3)),
        highlight + chroma * (1 + cos(hue + TAU / 3)),
    )
}

mut progress = 0
sig phase = TAU * progress
let ripple_shader = rings(phase = phase, shadow = Color("dark4"), tint = Color("blue1"))
let plasma_shader = plasma(phase = phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = plasma_shader)}/>
    </Box>
</Box>
animate(progress, to = 1, duration = 6s, ease = "linear")
```

### `ShaderContext` 与支持的子集

- `ctx.u`、`ctx.v` 和 `ctx.uv` 提供从左上角起算的归一化坐标。
- `ctx.resolution` 提供以像素为单位的纹理尺寸，`ctx.aspect` 为宽度除以高度的宽高比，`ctx.dpi` 提供视口 DPI。
- 已绑定的实参仍会接受类型检查；已绑定的 `sig` 参数会在每一帧重新采样，并自动更新 GPU 纹理。
- 省略 `ShaderTexture` 上的 `size` 可使其与 `Image` 帧的像素尺寸保持一致，或传入 `size` 以生成固定分辨率的[纹理](types/textures.md)。
- 支持的绑定输入类型：无单位 `Number`、`Bool`、`Color` 以及固定长度的数值列表。
- 支持的函数体结构：算术运算、比较运算、`let`、`if`、`return`、常量列表索引、`Rgb`、字面量 `Color`、RGB 通道读取、受支持的数学函数以及对纯辅助函数的直接调用。GPU 求值使用 32 位浮点数；请返回归一化的有限颜色通道值。

### CPU 与 GPU 上的数学运算

普通 Ebi 代码与纹理、材质、顶点及片元着色器共享相同的标量与向量运算。标量运算包括 `fract`、`lerp`、`smoothstep`、`clamp` 以及三角函数；向量运算包括 `dot`、`norm`、`normalize` 和 `cross`。着色器向量请使用包含 2 至 4 个数值的定长列表，`cross` 则需使用包含 3 个数值的定长列表。对零向量执行归一化会返回零向量。

两个梯度噪声函数均接收二元列表 `List<Number, 2>`，并返回 `[value, dx, dy]`，其中 `dx` 和 `dy` 是相对于输入坐标的解析偏导数。它们既可用于普通 Ebi 代码，也可用于网格顶点与片元着色器。

| 函数 | 晶格与插值方式 |
| --- | --- |
| `perlin_noise([x, y])` | 方形晶格上采用五次插值的改进型 Perlin 噪声。 |
| `simplex_noise([x, y])` | 三角形晶格上带径向衰减的 Simplex 梯度噪声。 |

### 导出 WGSL

`shader_wgsl(shader = ripple_shader)` 会返回生成的 WGSL 计算着色器源码，而不会实际执行 GPU 通道。WebGPU 宿主会将 RGBA8 存储纹理绑定到 group 0 binding 0，并以 8×8 工作组进行调度。binding 1 是一个只读的紧凑排列 32 位浮点缓冲区，起始为 DPI，其后按生成源码中标明的偏移量依次存放各个已绑定的实参（`Bool` 使用 0/1；`Color` 使用非预乘 sRGBA 通道）。
