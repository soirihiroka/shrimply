# 材质与效果

使用 `material=...` 为 [`Box`](../layout.md) 赋予物理或程序化表面质感，
或使用 `effects=[...]` 为视觉图层附加渲染后的 GPU 像素调节效果。

## 表面材质

`Box` 可在布局与圆角属性之外接受一个 `Material`
（使用 `corner_style="continuous"` 可获得平滑的超椭圆圆角）：

```ebi-demo-open
fn<sig> sheen(ctx: ShaderContext, sig sweep: Number, shade: Color, shine: Color): Color {
    let light = max(0, 1 - 4 * abs(ctx.u - 0.45 * ctx.v - sweep))
    return Rgb(
        lerp(shade.to_rgb().red, shine.to_rgb().red, light),
        lerp(shade.to_rgb().green, shine.to_rgb().green, light),
        lerp(shade.to_rgb().blue, shine.to_rgb().blue, light),
    )
}

mut progress = 0.12
sig sweep = -0.42 + 1.46 * progress
let glass = Material.glass(blur=4pt, refraction=14pt, tint=Color("yellow1").alpha(24%))
let highlight = sheen(sweep=sweep, shade=Color("dark4"), shine=Color("blue1"))

<Box w-full h-full p-14 gap-10 flex-row items-center fill="dark4">
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Glass</Text>
        <Box w-full h-108 rounded-14 flex-row items-center justify-center fill="dark3" overflow="hidden">
            <Box absolute w-full h-full p-6 gap-5 flex-row>
                <Box flex-1 h-full rounded-3 fill="orange1"/>
                <Box flex-1 h-full rounded-3 fill="blue2"/>
                <Box flex-1 h-full rounded-3 fill="green1"/>
                <Box flex-1 h-full rounded-3 fill="purple2"/>
                <Box flex-1 h-full rounded-3 fill="yellow1"/>
            </Box>
            <Box w-76% h-66% rounded-18 corner_style="continuous" material={glass}/>
        </Box>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous"
            material={Material.marble(color=Color("green1"), vein=Color("green5"), contrast=0.65)}/>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader=highlight)}/>
    </Box>
</Box>

animate(progress, to=1, duration=1.8s, ease="linear")
wait(350ms)
```

| 材质 | 参数与行为 |
| --- | --- |
| `Material.glass(blur?, refraction?, tint?)` | 对同一图层中先前绘制的内容进行折射和模糊，并带有随背景亮度变化的高光边缘与倒角（`blur` 和 `refraction` 单位为点；`tint` 的透明度决定着色强度）。 |
| `Material.paper(color?, grain?, scale?, seed?)` | 细腻纤维与柔和渐变噪声（`grain` 范围为 `0..1`，`scale` 范围为 `0.01..100`）。整数 `seed` 可确定性复现，小数 `seed` 在相邻图案之间平滑淡入淡出。 |
| `Material.eggshell(color?, grain?, scale?)` | 哑光微颗粒质感，颗粒下带有柔和的色调起伏，与 `paper` 共享 `color`、`grain` 和 `scale`。 |
| `Material.marble(color?, vein?, contrast?, scale?)` | 带有柔和纹理的石材（`color` 和 `vein` 默认为 `light1` 和 `light5`；`contrast` 范围为 `0..1`，默认 `0.35`；`scale` 范围为 `0.01..100`）。 |
| `Material.hatches(color?, density?, angle?, width?, crosshatch?, length?, roughness?)` | 绘制在盒子 `fill` 之上的重叠墨水笔触束（默认：每 100pt `50` 笔、宽 `0.45pt`、角度约 `45deg`；`roughness` 范围为 `0..1`；`crosshatch=false` 仅保留一个主方向）。 |
| `Material.shader(shader)` | 在盒子表面逐像素运行 [2D 像素着色器](shaders.md#2d-pixel-shaders)（`ShaderContext -> Color`），当绑定的 `sig` 参数变化时实时更新。 |

### 纸张、蛋壳纹与排线

表面质感会在 `Box` 平移或旋转时始终锚定在其自身上：

```ebi-demo-open
let blue = Color("blue1")
mut seed = 0
sig animated_paper = Material.paper(color=blue, seed=seed)
let ink = Color("dark4").alpha(72%)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Animated paper</Text>
        <Box w-full h-134 rounded-6 material={animated_paper}/>
    </Box>
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-134 rounded-6 material={Material.eggshell(color=blue)}/>
    </Box>
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-134 rounded-6 fill="light2" material={Material.hatches(color=ink)}/>
    </Box>
</Box>

animate(seed, to=2, duration=2.4s, ease="linear")
animate(seed, to=0, duration=2.4s, ease="linear")
```

## GPU 像素效果

可在 [`Image`](../elements/media.md)、[`Video`](../elements/media.md#video)、带 `Material` 的 `Box`
或整个 [`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry) 图层的 `effects=[...]` 中传入最多
8 个 `Effect` 值。效果会按列表顺序在 GPU 上执行，并支持实时信号：

```ebi-demo-open
let base = Material.marble(color=Color("blue1"), vein=Color("blue5"), contrast=0.75)
mut stops = 0

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Color correction</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.color_correction(exposure=stops, hue=40deg * stops)]}/>
    </Box>
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Duotone</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.duotone(shadow=Color("dark5"), highlight=Color("orange2"))]}/>
    </Box>
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Posterize</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.posterize(levels=5)]}/>
    </Box>
</Box>

animate(stops, to=1.1, duration=1.5s, ease="smootherstep")
animate(stops, to=0, duration=1.5s, ease="smootherstep")
```

| 效果 | 参数 |
| --- | --- |
| `Effect.color_correction(...)` | `exposure`（曝光档数，默认 `0`）、`gamma`（`1`）、`temperature`、`tint`、`brightness`、`contrast`、`hue`（`Angle`，`0deg`）、`saturation`（`1`）、`value`（`1`）。 |
| `Effect.invert(amount=1)` | 向反相 RGB 通道混合（`0..1`）。 |
| `Effect.posterize(levels=6)` | 将颜色通道量化为离散色阶。 |
| `Effect.duotone(shadow, highlight)` | 将亮度映射到两个 `Color` 端点之间。 |
| `Effect.threshold(threshold=0.5, low, high)` | 按亮度阈值将像素划分为 `low` 和 `high` 两种颜色。 |
| `Effect.channel_mixer(red, green, blue)` | 根据 3 元素权重列表 `[r, g, b]` 重新映射 RGB 输出通道。 |
