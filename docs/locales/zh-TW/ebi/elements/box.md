# Box 與版面配置

```ebi-demo-open
fn tiles(): List<Element> {
    return [
        <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-purple3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-orange3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-green3/>,
    ]
}

let row_count = 4
let label_height = 15pt
let section_gap = 5pt

fn caption(label: String): Element {
    return <Text text-sm height={label_height} fill="light1">{label}</Text>
}

mut compression = 0
sig row_width = 100% - 42% * compression
sig row_height = 32pt - 6pt * compression
sig column_width = 100% - 18% * compression
sig column_height = row_count * row_height + (row_count - 1) * (label_height + 2 * section_gap)

<Box w-94% h-244 p-10 gap-12 flex-row items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Box w-70% shrink-0 flex-col gap={section_gap}>
        {caption("Fixed gap")}
        <Box width={row_width} height={row_height} p-6 flex-row gap-10 items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space between")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-between items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space around")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-around items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Row growth")}
        <Box width={row_width} height={row_height} p-6 gap-10 flex-row rounded-8 bg-dark3>
            <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>
            <Box basis-48 grow h-full rounded-5 bg-purple3/>
            <Box basis-52 flex_grow={2} h-full rounded-5 bg-orange3/>
            <Box w-26 h-full shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
    <Box grow flex-col gap={section_gap}>
        {caption("Column growth")}
        <Box width={column_width} height={column_height} p-6 gap-6 flex-col items-center rounded-8 bg-dark3>
            <Box w-26 h-18 shrink-0 rounded-5 bg-blue3/>
            <Box w-26 basis-60 grow rounded-5 bg-purple3/>
            <Box w-26 basis-60 flex_grow={2} rounded-5 bg-orange3/>
            <Box w-26 h-18 shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
</Box>

wait(450ms)
animate(compression, to=1, duration=1100ms, ease="smootherstep")
wait(450ms)
animate(compression, to=0, duration=1100ms, ease="smootherstep")
```

隨著方塊調整大小，`gap-10` 會讓第一列的圖塊保持 10 點的間距。`justify-between` 會將可用空間分配在各圖塊之間。使用 `justify-around` 時，外側邊緣的間距會是圖塊之間間距的一半。

在成長範例中，藍色與綠色圖塊透過 `shrink-0` 維持其主軸尺寸。紫色與橘色圖塊則從各自的 `basis-*` 尺寸開始，並在空間不足時縮小。當有足夠的擴展空間時，橘色所佔用的額外空間會是紫色的兩倍。這在橫列中會改變寬度，在直欄中則會改變高度。

請使用 [動畫](../animation.md) 來編排動作播放的時機。它的間距與內距使用的是時間長度。

## 排列子元素

`Box` 預設為透明，並會將其子元素垂直堆疊。一般的 `Box` 會填滿可用寬度，並由其子元素決定高度。使用 `flex-row` 可設定為水平流向排列，或使用 `flex-col` 設定為垂直彈性流向排列。未設定寬度的彈性方塊會在可用寬度內貼合其內容大小；加上 `w-full` 即可填滿該空間。

| 實用屬性 | 效果 |
| --- | --- |
| `gap-8`、`p-16` | 在子元素之間或內容周圍增加間距。 |
| `items-start`、`items-center`、`items-end` | 沿著交叉軸方向對齊子元素。 |
| `justify-start`、`justify-center`、`justify-end`、`justify-between`、`justify-around` | 沿著主軸方向分布子元素。 |
| `grow`、`shrink`、`basis-80` | 控制子元素如何使用可用空間。 |
| `flex-wrap` | 當子元素空間不足時換至新的一列或新的一欄。 |

## 設定元素大小與位置

```ebi-demo-open
fn tile(width: Length, color: Color): Element {
    return <Box width={width} h-26 shrink-0 rounded-5 fill={color}/>
}

mut wrap_width = 100%

<Box w-94% p-12 gap-7 flex-col items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Text text-sm fill="light1">Fixed, growing, and percentage widths</Text>
    <Box w-full h-42 p-6 gap-6 flex-row rounded-8 bg-dark3>
        <Box w-66 h-full shrink-0 rounded-5 bg-blue4 flex-row items-center justify-center>
            <Text text-sm fill="light1">66pt</Text>
        </Box>
        <Box basis-48 grow h-full rounded-5 bg-purple4 flex-row items-center justify-center>
            <Text text-sm fill="light1">Grow</Text>
        </Box>
        <Box w-28% h-full rounded-5 bg-green5 flex-row items-center justify-center>
            <Text text-sm fill="light1">28%</Text>
        </Box>
    </Box>
    <Text text-sm fill="light1">Wrapping fixed-width tiles</Text>
    <Box width={wrap_width} p-6 gap-6 flex-row flex-wrap rounded-8 bg-dark3>
        {tile(50pt, Color("blue3"))}
        {tile(66pt, Color("purple3"))}
        {tile(42pt, Color("orange3"))}
        {tile(58pt, Color("green3"))}
        {tile(46pt, Color("red3"))}
        {tile(62pt, Color("yellow3"))}
    </Box>
</Box>

wait(600ms)
animate(wrap_width, to=55%, duration=900ms, ease="smootherstep")
wait(600ms)
animate(wrap_width, to=100%, duration=900ms, ease="smootherstep")
```

第一個圖塊維持其 66 點的寬度。第二個從 48 點的基準尺寸開始，並擴展填補剩餘空間。第三個則從該列內容寬度的 28% 開始。在第二列中，隨著容器變窄，`flex-wrap` 會將圖塊移至新行。

使用 `w-240` 或 `h-100` 可以點（point）為單位設定大小。與 Tailwind 相同，`w-full` 是 `width={100%}` 的簡寫。它會採用父元素扣除內距後的內容寬度，或頂層元素的畫布寬度。在水平彈性列中，它可能會縮小以與同層元素共用空間；若該項目必須保持完整寬度，請使用 `shrink-0`。

使用 `width={60%}` 可設定其他百分比，或使用 `h-full` 來填滿父元素設定的高度。明確指定的屬性會覆寫工具類別。

使用 `x_align={Align.Center}` 或 `y_align={Align.End}` 可對齊元素本身。`position={[x, y]}` 則可偏移其位置。帶有 `absolute` 的子元素可以疊加在同層元素上方，而不會佔用版面流向中的空間。關於裁切且可捲動的方塊，請參閱[捲動](#scrolling)。

## 表面材質

`Box` 除了可搭配常見的版面屬性外，也支援傳入 `material`。`corner_style="continuous"` 可讓每條直邊轉入圓角的過渡更為柔和。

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
let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("yellow1").alpha(24%))
let press_example = <Box w-full h-108 rounded-18 corner_style="continuous" fill="purple5"/>
let highlight = sheen(sweep = sweep, shade = Color("dark4"), shine = Color("blue1"))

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
        <Text text-sm fill="light1">Press ripple</Text>
        {press_example}
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader = highlight)}/>
    </Box>
</Box>

<Animation flow="parallel">
    {press_example.ripple(tint = Color("purple1").alpha(85%), origin = [0.27, 0.58], grain = 0.65)}
    {animate(progress, to = 1, duration = 1.8s, ease = "linear")}
</Animation>
wait(350ms)
```

- `Material.glass` 會對同一圖層中先前的繪製內容進行取樣，並對背景進行折射與模糊處理。發亮邊緣與較暗的斜角會依據帶色調背景的亮度做出反應。將 `blur` 設為以點為單位的高斯標準差，並將 `refraction` 設為以點為單位的最大折射偏移量。調整色調的 Alpha 值即可改變其強度。
- `Material.shader` 會直接在方塊表面執行 GPU 函式。繫結的 `sig` 引數會隨著訊號變化更新著色器。如需了解 `ShaderContext` 的欄位，請參閱 [GPU 函式](../functions.md#gpu-functions)。

### 紙張

`Material.paper` 會在平滑的紙面上呈現細微纖維與淡雅的漸層雜訊。設定 `color` 可指定紙張底色，`grain`（0 到 1）控制紋理強度，`scale`（0.01 到 100）控制紋理大小。此表面質感會隨所屬方塊一起移動與旋轉。

將 `seed` 設為整數可產生可重複的圖樣；小數種子則會混合相鄰的圖樣。下方的藍色紙張會將 `seed` 從 0 動畫變化到 2 再回到 0。

```ebi-demo-open
let white = Material.paper()
let blue = Color("blue1")
mut seed = 0
sig blue_paper = Material.paper(color = blue, seed = seed)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Paper</Text>
        <Box w-full h-144 rounded-4 material={white}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Blue paper</Text>
        <Box w-full h-144 rounded-4 material={blue_paper}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-144 rounded-4 material={Material.eggshell(color = blue)}/>
    </Box>
</Box>

animate(seed, to = 2, duration = 3s, ease = "linear")
animate(seed, to = 0, duration = 3s, ease = "linear")
```

### 蛋殼紋

`Material.eggshell` 會賦予表面細緻的卵石顆粒質感，並在顆粒之下呈現柔和的色調變化。右側色票使用了與旁邊紙張相同的藍色。蛋殼紋同樣支援 `color`、`grain` 與 `scale` 控制項。

### 大理石

`Material.marble` 會繪製具有柔和紋路的石材。`color` 與 `vein` 預設為 Adwaita 的 `light1` 與 `light5`。`contrast` 設定紋路強度（0 到 1），預設為 0.35。`scale` 設定圖樣大小（0.01 到 100），數值越大間距越寬。方塊移動或旋轉時，石材紋路會固定跟隨方塊。

```ebi-demo-open
let cool = Material.marble(color = Color("blue1"), vein = Color("blue5"), contrast = 0.65)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-128 rounded-8 material={Material.marble()}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Blue marble</Text>
        <Box w-full h-128 rounded-8 material={cool}/>
    </Box>
</Box>
```

### 排線

`Material.hatches` 會在方塊填色上方繪製多組重疊的細緻墨水筆畫。預設每 100 點配置 50 條筆畫，每條寬 0.45 點，方向圍繞 `45deg` 變化。調整 `density` 可改變間距，調整 `width` 可改變粗細，調整 `length` 可縮放筆畫組的長度。`roughness` 會在 0 到 1 之間變化筆畫方向。將 `crosshatch = false` 即可僅保留單一方向的排線。

```ebi-demo-open
let ink = Color("dark4").alpha(72%)
<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-128 rounded-8 fill="light2" material={Material.hatches(color = ink)}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">One main angle</Text>
        <Box w-full h-128 rounded-8 fill="light2"
            material={Material.hatches(color = ink, crosshatch = false)}/>
    </Box>
</Box>
```

## 漣漪效果

`box.ripple()` 會在方塊上播放短暫的按壓水波動畫。它會從 `origin` 開始擴散，預設為中心點；使用 `[0, 0]` 代表左上角，`[1, 1]` 代表右下角。設定 `tint` 可變更顏色，設定 `grain=0` 則可移除邊緣閃爍顆粒。

預設持續時間為 `825ms`，並採用 Android 的 `fast_out_slow_in` 按壓曲線與線性釋放曲線。設定 `duration` 可同時縮放兩個階段，或傳入 `ease` 來控制整個效果的水波變化。緩動可以是如 `"linear"` 的名稱，或是將正規化時間映射至 0 到 1 水波進度的純量 [Curve](../types/curves.md)。

## 捲動

在 `Box` 上設定 `overflow`（或 `overflow_x` 與 `overflow_y`）即可裁切子元素並為捲動位置製作動畫：

- `"auto"` — 內容溢出時顯示捲軸
- `"scroll"` — 永遠顯示捲軸
- `"hidden"` — 裁切內容並透過程式控制捲動
- `"visible"` — 允許子元素延伸超出方塊範圍（雙軸都必須為 `"visible"`）

```ebi-demo-open
fn Row(label: String, color: String): Element {
    return <Box shrink-0 p-12 rounded-lg fill={Color(color)}>
        <Text text-lg>{label}</Text>
    </Box>
}

let viewport = <Box w-54% h-52% flex-col p-10 gap-8 rounded-xl bg-card_bg_dark
    overflow-y-auto x_align={Align.Center} y_align={Align.Center}>
    {Row("01 · Start", "blue4")}
    {Row("02 · Keep going", "purple4")}
    {Row("03 · Almost there", "green5")}
    {Row("04 · End", "orange5")}
</Box>
viewport
wait(400ms)
viewport.scroll_to(y=100%, duration=1.3s, ease="smootherstep")
wait(400ms)
viewport.scroll_to(y=0%, duration=1.3s, ease="smootherstep")
```

```ebi-signature
view.scroll_to(
    to?: List<Length, 2> | List<Percent, 2>,
    x?: Length | Percent, y?: Length | Percent,
    line?: Number, range?: CodeRange,
    align: "nearest" | "start" | "center" | "end" = "nearest",
    duration: Duration = 300ms, ease: Easing = "spring"
): Animation
```

使用 `to` 可同時捲動雙軸，使用 `x` 或 `y` 可捲動單軸，或搭配 [Code](../code.md) 使用 `line` / `range`（行號從 1 開始）。在多個檢視上設定 `scroll={offset}`，並以 `animate(...)` 為 `offset` 製作動畫，即可讓它們同步捲動。
