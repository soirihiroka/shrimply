# 材質與效果

透過 `material=...` 為 [`Box`](../layout.md) 賦予物理或程序化表面質感，
或透過 `effects=[...]` 為視覺圖層附加算繪後的 GPU 像素調整效果。

## 表面材質

`Box` 可在版面與圓角屬性之外接受一個 `Material`
（使用 `corner_style="continuous"` 可獲得平滑的超橢圓圓角）：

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

| 材質 | 參數與行為 |
| --- | --- |
| `Material.glass(blur?, refraction?, tint?)` | 對同一圖層中先前繪製的內容進行折射與模糊，並帶有會隨背景亮度變化之發光邊緣與倒角（`blur` 與 `refraction` 單位為點；`tint` 的透明度決定著色強度）。 |
| `Material.paper(color?, grain?, scale?, seed?)` | 細緻纖維與柔和漸層雜訊（`grain` 範圍為 `0..1`，`scale` 範圍為 `0.01..100`）。整數 `seed` 可確定性重現；小數 `seed` 則會在相鄰圖案間平滑交錯淡化。 |
| `Material.eggshell(color?, grain?, scale?)` | 霧面微顆粒質感，顆粒下帶有柔和的色調變化，與 `paper` 共用 `color`、`grain` 與 `scale`。 |
| `Material.marble(color?, vein?, contrast?, scale?)` | 帶有柔和紋理的石材（`color` 與 `vein` 預設為 `light1` 與 `light5`；`contrast` 範圍為 `0..1`，預設 `0.35`；`scale` 範圍為 `0.01..100`）。 |
| `Material.hatches(color?, density?, angle?, width?, crosshatch?, length?, roughness?)` | 繪製於方塊 `fill` 之上的重疊墨水筆觸束（預設：每 100pt `50` 筆、寬 `0.45pt`、角度約 `45deg`；`roughness` 範圍為 `0..1`；`crosshatch=false` 僅保留單一主方向）。 |
| `Material.shader(shader)` | 在方塊表面求值 [2D 像素著色器](shaders.md#2d-pixel-shaders)（`ShaderContext -> Color`），當繫結的 `sig` 引數變更時即時更新。 |

### 紙張、蛋殼紋與排線

表面質感在 `Box` 平移或旋轉時會始終錨定於其自身：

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

可在 [`Image`](../elements/media.md)、[`Video`](../elements/media.md#video)、具備 `Material` 的 `Box`
或整個 [`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry) 圖層的 `effects=[...]` 中傳入最多
8 個 `Effect` 值。效果會依清單順序在 GPU 上執行，並接受即時訊號：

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

| 效果 | 參數 |
| --- | --- |
| `Effect.color_correction(...)` | `exposure`（曝光格數，預設 `0`）、`gamma`（`1`）、`temperature`、`tint`、`brightness`、`contrast`、`hue`（`Angle`，`0deg`）、`saturation`（`1`）、`value`（`1`）。 |
| `Effect.invert(amount=1)` | 朝反相 RGB 通道混合（`0..1`）。 |
| `Effect.posterize(levels=6)` | 將色彩通道量化為離散色階。 |
| `Effect.duotone(shadow, highlight)` | 將亮度對應至兩個 `Color` 端點之間。 |
| `Effect.threshold(threshold=0.5, low, high)` | 依亮度閾值將像素劃分為 `low` 與 `high` 兩種顏色。 |
| `Effect.channel_mixer(red, green, blue)` | 依 3 元素權重清單 `[r, g, b]` 重新對應 RGB 輸出通道。 |
