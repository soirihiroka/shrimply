# 函式

為函式指定具型別的參數與回傳型別後，即可依名稱或使用 [XML 標籤語法](syntax.md#xml-tag-syntax)呼叫它。

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

泛型函式支援型別參數預設值（`<T = Data>`）與約束（`<T: Numeric>`）。你可以依宣告順序傳入型別引數，或以名稱指定，例如 `choose<Right = String>(...)`。位置引數須位於具名引數之前。省略的型別引數仍可被推論或使用其宣告的預設值。泛型型別別名也接受具名引數。

## 純函式與能力

函式預設為純函式（pure）：它們可以讀取自己的引數、不可變的外部 `let` 值與純輔助函式，並能變動區域暫存變數。若要讀取或寫入外部狀態、接收即時訊號（live signal），或執行外部讀取，則必須在宣告中明確指定能力（capability）：

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` 允許使用可變參數與可觀察的寫入操作。
- `sig` 允許使用即時訊號參數與訊號回傳值。
- `ref` 允許讀取外部可變／訊號狀態或外部資源。

能力是函式型別的一部分（例如 `fn (value: Number): Number` 或 `fn<ref> (): Number`），且呼叫端必須允許其所呼叫之函式所需的每一項能力。布林的 `assert(condition, message=...)` 與唯讀資料查詢皆為純操作。

## 訊號參數與回傳值

一般參數會在呼叫時取樣當下的值。若要讓值保持即時更新，請在參數與回傳型別加上 `sig` 標記（並為函式加上 `<sig>` 能力）：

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

`sig` 參數也接受常數。寫作 `: sig List<Number>` 即可回傳即時串列。

## 匿名函式

匿名函式使用相同的具型別參數與回傳語法，並會擷取詞法繫結（lexical binding）：

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## 部分套用

對單一子句函式提供一或多個具名引數，同時保留至少一個必要引數未指定，即可建立一個接收其餘參數的新函式。Ebi 會立即對已繫結的引數進行型別檢查。一旦所有必要引數皆已提供，Ebi 便會呼叫該函式，並以預設值填入任何省略的選用參數。

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

一般已繫結引數會在建立部分函式時取樣，而已繫結的 `sig` 參數則會保持即時更新。部分函式可作為引數傳遞、回傳、儲存於記錄或串列中，或傳遞給 [GPU 函式](#gpu-functions)。

## 守衛函式子句

函式可以宣告多個互不相交的子句，並透過字串常值或數值精化（numeric refinement）來選擇：

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int` 是 `Number` 的整數精化型別。比較運算需要相符的單位（例如 `Duration <= 1s`）。各子句的定義域必須可證明互不相交——重疊的子句會直接產生編譯錯誤，而非依原始碼順序解析。

## 函式文件

直接在函式宣告上方加上連續的 `#` 或 `##` 註解行即可為其撰寫文件。語言伺服器會在懸停提示、自動完成與簽章說明中算繪該 Markdown 摘要。使用 `@param` 說明參數、`@returns` 說明回傳結果，以及 `@example` 提供範例：

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

在各多載子句上方分別撰寫文件註解，即可個別說明每個子句。

## GPU 函式

接收 `ctx: ShaderContext` 並回傳 `Color` 的 Ebi 函式，可透過 `ShaderTexture` 或 `Material.shader` 在 GPU 上逐紋素（texel）執行。請使用[部分套用](#partial-application)依名稱繫結 uniform 與即時 `sig` 參數：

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

### `ShaderContext` 與支援的子集

- `ctx.u`、`ctx.v` 與 `ctx.uv` 提供從左上角起算的正規化座標。
- `ctx.resolution` 提供以像素為單位的紋理大小，`ctx.aspect` 為寬度除以高度，而 `ctx.dpi` 提供檢視埠 DPI。
- 已繫結的引數會維持型別檢查；已繫結的 `sig` 參數會在每個影格取樣並自動更新 GPU 紋理。
- 在 `ShaderTexture` 上省略 `size` 可使其符合 `Image` 影格的像素尺寸，或傳入 `size` 以使用固定解析度的[紋理](types/textures.md)。
- 支援的已繫結輸入型別：無單位的 `Number`、`Bool`、`Color` 與固定大小的數值串列。
- 支援的主體結構：算術運算、比較運算、`let`、`if`、`return`、常數串列索引、`Rgb`、常值 `Color`、RGB 通道讀取、支援的數學函式，以及直接呼叫純輔助函式。GPU 運算使用 32 位元浮點數；請回傳正規化的有限顏色通道值。

### CPU 與 GPU 上的數學運算

一般 Ebi 程式碼與紋理、材質、頂點及片段著色器共用純量與向量運算。純量運算包含 `fract`、`lerp`、`smoothstep`、`clamp` 與三角函式。向量運算包含 `dot`、`norm`、`normalize` 與 `cross`。著色器向量請使用長度為 2 至 4 的固定長度數字串列，`cross` 則使用 3 個數字。對零向量進行正規化會回傳零。

兩個梯度雜訊函式皆接收包含兩個元素的 `List<Number, 2>`，並回傳 `[value, dx, dy]`，其中 `dx` 與 `dy` 為相對於輸入座標的解析偏導數。它們可用於一般 Ebi 程式碼以及網格的頂點與片段著色器中。

| 函式 | 晶格與插值 |
| --- | --- |
| `perlin_noise([x, y])` | 在方形晶格上採用五次插值的改進型 Perlin 雜訊。 |
| `simplex_noise([x, y])` | 在三角形晶格上具有徑向衰減的 Simplex 梯度雜訊。 |

### 匯出 WGSL

`shader_wgsl(shader = ripple_shader)` 會回傳產生的 WGSL 計算著色器原始碼，而不會執行 GPU 通道。WebGPU 主機端會在 group 0 binding 0 繫結一個 RGBA8 儲存紋理，並以 8×8 的工作群組進行分派（dispatch）。Binding 1 是一個唯讀的緊密封裝 32 位元浮點數緩衝區，開頭為 DPI，接著是依產生原始碼中所命名偏移量排列的已繫結引數（`Bool` 使用 0/1；`Color` 使用未預乘的 sRGBA 通道）。
