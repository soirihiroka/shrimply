# 著色器

撰寫具型別的 Ebi 函式，將其編譯為 2D 紋理、方塊材質與可程式化 3D 網格所用的
WebGPU 著色器，並使用[部分套用](../functions.md#partial-application)依名稱繫結
常數與即時 `sig` uniform。

## 2D 像素著色器

任何接收 `ctx: ShaderContext` 並回傳 `Color` 的純 Ebi 函式或 `<sig>` Ebi 函式，
都可以驅動 `ShaderTexture(shader=...)` 或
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

### `ShaderContext` 與著色器子集

- `ctx.u`、`ctx.v` 與 `ctx.uv` 是從左上角起算的 `0..1` 正規化座標；
  `ctx.resolution` 是以像素為單位的 `[width, height]`；`ctx.aspect` 是 `width / height`；
  `ctx.dpi` 是檢視埠 DPI。
- 在 `ShaderTexture(shader=...)` 中省略 `size`，即可自動符合所顯示 [`Image`](../elements/media.md)
  的像素大小；傳入 `size=[w, h]` 則可烘焙固定大小的 [`Texture`](textures.md)。
- 無單位 `Number`、`Bool`、`Color` 以及固定長度的數值 `List`。繫結的 `sig` 引數會在每一影格重新取樣。
- 算術運算、比較、`let`、`if`、`return`、常數清單索引、`Rgb`、字面值 `Color`、
  `.to_rgb()` 通道讀取、共用數學函式，以及對純輔助函式的呼叫（在 GPU 上以 32 位元浮點數求值）。
- `shader_wgsl(shader=ripple_shader)` 會回傳編譯後的 WGSL 計算著色器原始碼字串，
  而不會實際派發 GPU 通道。

## CPU 與 GPU 共用的數學運算與雜訊

一般 Ebi 運算式與 GPU 著色器共用純量運算（`fract`、`lerp`、`smoothstep`、`clamp`、
三角函式）、2–4 元素數值清單上的向量運算（`dot`、`norm`、`normalize` 以及 3 元素 `cross`，
其中正規化零向量會回傳零），以及附帶解析導數的 2D 梯度雜訊：

| 函式 | 回傳值 | 晶格與內插 |
| --- | --- | --- |
| `perlin_noise([x, y])` | `[value, dx, dy]` | 正方形晶格上採用五次內插的改良 Perlin 雜訊。 |
| `simplex_noise([x, y])` | `[value, dx, dy]` | 三角形晶格上具徑向衰減的 Simplex 梯度雜訊。 |

## 3D 網格著色器

[`Mesh3D`](../elements/scenes.md#3d-scenes-and-geometry) 支援四個選用的 GPU 階段，
既可用於位移並著色既有網格，也可在 GPU 上程序化生成頂點與三角形。當片段輸出始終完全
不透明時，設定 `opaque=true` 即可略過透明通道。

| `Mesh3D` 參數 | 內容參數 | 回傳型別 | 用途 |
| --- | --- | --- | --- |
| `vertex` | `ctx: VertexContext`（`{position: List<Length, 3>, normal: List<Number, 3>}`） | `List<Length, 3>` 或 `{position: List<Length, 3>, varying: V}` | 位移物件空間頂點，並可選擇性輸出最多 8 個內插 varying 分量。 |
| `fragment` | `ctx: FragmentContext`（`{position, normal, front_facing: Bool, pixel_size: Length}`），外加選用 `varying: V` | `Color` | 著色每個片段；最多可繫結 4 個 [`Texture`](textures.md) 引數並呼叫 `tex.sample(uv, repeat_x=...)`。 |
| `generate_vertex`（搭配 `vertex_count`） | `ctx: MeshIndex`（`{index, vertex_count, triangle_count}`） | `MeshVertex`（`{position: List<Length, 3>, normal: List<Number, 3>}`） | 在 GPU 上程序化建立網格頂點，無須從 CPU 上傳頂點清單。 |
| `generate_triangle`（搭配 `triangle_count`） | `ctx: MeshIndex`（`{index, vertex_count, triangle_count}`） | `List<Number, 3>` | 在 GPU 上輸出從零開始的 `[i0, i1, i2]` 頂點索引三元組。 |

### 頂點與片段變形

```ebi-scene
../scenes/mesh_ball.ebi
```

### 程序化 GPU 網格生成（海洋）

透過 `generate_vertex` 與 `generate_triangle` 在 GPU 上生成的程序化海洋網格：

```ebi-scene
../scenes/mesh_shaders.ebi
```

[場景原始碼](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Blender 雜訊倍頻](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
