# 着色器

编写带类型的 Ebi 函数，将其编译为用于 2D 纹理、盒子材质和可编程 3D 网格的
WebGPU 着色器，并利用[部分应用](../functions.md#partial-application)按名称绑定
常量和实时 `sig` uniform。

## 2D 像素着色器

任何接收 `ctx: ShaderContext` 并返回 `Color` 的纯 Ebi 函数或 `<sig>` Ebi 函数，
都可以驱动 `ShaderTexture(shader=...)` 或
[`Material.shader(shader=...)`](materials-and-effects.md#surface-materials)：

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
let ripple_shader = rings(phase=phase, shadow=Color("dark4"), tint=Color("blue1"))
let plasma_shader = plasma(phase=phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader=ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader=plasma_shader)}/>
    </Box>
</Box>
animate(progress, to=1, duration=6s, ease="linear")
```

### `ShaderContext` 与着色器子集

- `ctx.u`、`ctx.v` 和 `ctx.uv` 是从左上角起算的 `0..1` 归一化坐标；
  `ctx.resolution` 为像素单位的 `[width, height]`；`ctx.aspect` 为 `width / height`；
  `ctx.dpi` 为视口 DPI。
- 在 `ShaderTexture(shader=...)` 中省略 `size` 会自动匹配所显示 [`Image`](../elements/media.md)
  的像素尺寸；传入 `size=[w, h]` 则可烘焙固定尺寸的 [`Texture`](textures.md)。
- 无单位 `Number`、`Bool`、`Color` 以及定长数值 `List`。绑定的 `sig` 参数会在每一帧重新采样。
- 算术运算、比较、`let`、`if`、`return`、常量列表索引、`Rgb`、字面量 `Color`、
  `.to_rgb()` 通道读取、共享数学函数以及对纯辅助函数的调用（在 GPU 上以 32 位浮点数求值）。
- `shader_wgsl(shader=ripple_shader)` 会返回已编译的 WGSL 计算着色器源码字符串，
  而不实际派发 GPU 渲染通道。

## CPU 与 GPU 共享的数学运算和噪声

普通 Ebi 表达式与 GPU 着色器共享标量运算（`fract`、`lerp`、`smoothstep`、`clamp`、
三角函数）、2–4 元素数值列表上的向量运算（`dot`、`norm`、`normalize` 以及 3 元素 `cross`，
其中零向量归一化返回零），以及带解析导数的 2D 梯度噪声：

| 函数 | 返回值 | 晶格与插值 |
| --- | --- | --- |
| `perlin_noise([x, y])` | `[value, dx, dy]` | 正方形晶格上采用五次插值的改进 Perlin 噪声。 |
| `simplex_noise([x, y])` | `[value, dx, dy]` | 三角形晶格上带径向衰减的 Simplex 梯度噪声。 |

## 3D 网格着色器

[`Mesh3D`](../elements/scenes.md#3d-scenes-and-geometry) 支持四个可选的 GPU 阶段，
既可用于置换和着色现有网格，也可在 GPU 上程序化生成顶点和三角形。当片元输出始终完全
不透明时，设置 `opaque=true` 可跳过透明通道。

| `Mesh3D` 参数 | 上下文参数 | 返回类型 | 用途 |
| --- | --- | --- | --- |
| `vertex` | `ctx: VertexContext`（`{position: List<Length, 3>, normal: List<Number, 3>}`） | `List<Length, 3>` 或 `{position: List<Length, 3>, varying: V}` | 置换对象空间顶点，并可选输出最多 8 个插值 varying 分量。 |
| `fragment` | `ctx: FragmentContext`（`{position, normal, front_facing: Bool, pixel_size: Length}`），外加可选 `varying: V` | `Color` | 对每个片元着色；最多可绑定 4 个 [`Texture`](textures.md) 参数并调用 `tex.sample(uv, repeat_x=...)`。 |
| `generate_vertex`（配合 `vertex_count`） | `ctx: MeshIndex`（`{index, vertex_count, triangle_count}`） | `MeshVertex`（`{position: List<Length, 3>, normal: List<Number, 3>}`） | 在 GPU 上程序化构建网格顶点，无需从 CPU 上传顶点列表。 |
| `generate_triangle`（配合 `triangle_count`） | `ctx: MeshIndex`（`{index, vertex_count, triangle_count}`） | `List<Number, 3>` | 在 GPU 上输出从零开始的 `[i0, i1, i2]` 顶点索引三元组。 |

### 顶点与片元变形

```ebi-scene
../scenes/mesh_ball.ebi
```

### 程序化 GPU 网格生成（海洋）

使用 `generate_vertex` 和 `generate_triangle` 在 GPU 上生成的程序化海洋网格：

```ebi-scene
../scenes/mesh_shaders.ebi
```

[场景源码](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Blender 噪声倍频](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
