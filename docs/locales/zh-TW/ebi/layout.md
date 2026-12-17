# 版面配置

`Box` 是 Ebi 的通用版面配置容器與圓角矩形。它透過 flexbox 流排列子元素、裁切並捲動溢出的內容，並與[文字與字型](layout/text.md)、[程式碼](code.md)及[數學（TeX）](layout/tex.md)共用排版、溢出與尺寸工具類別。

如需了解方框的表面材質（`Material.*`）與 GPU 像素 `Effect`，請參閱[材質與效果](graphics/materials-and-effects.md)。若要使用相同的流模型在時間軸上安排動作，請參閱[動畫](animation.md)。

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


## 排列子元素

一般的 `Box` 為透明、會填滿可用寬度並垂直堆疊子元素。加上 `flex-row`（或 `flex`）可切換為水平彈性流，`flex-col` 則切換為垂直彈性流。未明確指定寬度的彈性容器會收縮以貼合內容；若需填滿父容器寬度，請加上 `w-full`。

| 工具類別或屬性 | 效果 |
| --- | --- |
| `flex-row`（`flex`）、`flex-col` | 水平或垂直彈性方向（`flex_direction`）。 |
| `gap-8`、`p-16` | 子元素之間的間距（`gap`）或方框內部留白（`padding`）。 |
| `items-start`、`items-center`、`items-end` | 交錯軸對齊（`align={Align.Center}`）。 |
| `justify-start`、`justify-center`、`justify-end`、`justify-between`、`justify-around` | 主軸分布（`justify={Justify.SpaceBetween}`）。 |
| `grow`、`grow-0`、`shrink`、`shrink-0`、`basis-80`、`flex-1`、`flex-none` | 主軸上的伸展、收縮與起始尺寸（`flex_grow`、`flex_shrink`、`flex_basis`）。 |
| `flex-wrap` | 空間不足時將子元素換行至其他列（`wrap=true`）。 |

## 尺寸、對齊與位置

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

- `w-240` 與 `h-100` 以點（pt）設定尺寸。`w-full` 與 `h-full` 會擴展至父元素內容方框（頂層則為畫布）的 `100%`；在水平彈性列中加上 `shrink-0` 可避免收縮。諸如 `w-28%` 的百分比工具類別也可直接套用於標籤。
- `x_align={Align.Center}` 與 `y_align={Align.End}` 可將元素錨定於其插槽內，`position={[x, y]}` 則依長度或百分比偏移元素。
- `absolute`（`position_mode="absolute"`）可疊加顯示元素，且不在父元素的流中佔用空間（預設為 `relative`）。
- 呼叫 `bg(Color("dark5"))`（亦支援反應式 `sig` 色彩）以設定場景背景色；在 Shrimply 中若要透明合成於下方軌道之上，請使用 `bg(Color("transparent"))`。

## 樣式工具類別

XML 標籤支援精簡的工具屬性，可直接轉譯為具型別的元素參數。明確指定的 `name={value}` 屬性一律會覆寫工具類別的預設值。

| 類別 | 工具類別 | 對應展開 |
| --- | --- | --- |
| 表面預設 | `card`、`raised`、`pill`、`suggested`、`destructive` | 預先設定的 `radius`、`fill` 與 `padding`（`card` = `card_bg_dark` 上的 12pt 圓角／內距；`pill` = 全圓角 + 8pt 內距）。 |
| 圓角半徑 | `rounded-none`、`rounded-sm`（4pt）、`rounded`（8pt）、`rounded-lg`（12pt）、`rounded-xl`（18pt）、`rounded-full`、`rounded-N` | 以點為單位的 `radius`（或 `"full"`）。搭配 `Box` 的 `corner_style="continuous"` 可呈現超橢圓（squircle）圓角。 |
| 填色與漸層 | `bg-COLOR`、`bg-linear-to-{t,tr,r,br,b,bl,l,tl}` + `from-*` / `via-*` / `to-*` | 實色 `fill` 或 `LinearGradient`；參閱[色彩與漸層](graphics.md#linear-gradients)。 |
| 邊框 | `border`（1pt）、`border-N`、`border-COLOR` | 以點為單位的 `border_width` 與 `border_color`。 |
| 尺寸與間距 | `w-N`、`w-N%`、`w-full`、`h-N`、`h-N%`、`h-full`、`basis-N`、`p-N`、`gap-N` | `width`、`height`、`flex_basis`、`padding` 與 `gap`。 |
| 排版 | `text-sm`（12pt）、`text-base`（16pt）、`text-lg`（20pt）、`text-xl`（24pt）、`title`（32pt）、`text-COLOR` | `font_size` 與文字 `fill`；參閱[文字與字型](layout/text.md)。 |
| 換行與溢出 | `whitespace-*`、`wrap-*`、`overflow-*`、`overflow-x-*`、`overflow-y-*` | 文字換行與捲動裁切規則。 |

## 溢出與捲動

在 `Box` 上設定 `overflow`（或 `overflow_x` 與 `overflow_y`）以裁切子元素並為捲動偏移製作動畫：

- `"auto"`：內容溢出時顯示捲軸
- `"scroll"`：一律顯示捲軸
- `"hidden"`：裁切內容並以程式控制捲動，不顯示捲軸
- `"visible"`：允許子元素超出方框範圍（兩軸皆須為 `"visible"`）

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

傳入 `to` 可同時捲動兩軸，傳入 `x` 或 `y` 捲動單軸，或在[程式碼](code.md)區塊上傳入 `line` / `range`（行號從 1 開始）。在多個檢視上繫結 `scroll={offset}` 並以 `animate(...)` 驅動 `offset`，即可同步捲動它們。

## 附著與版面配置查詢

使用 `Attach` 可讓標註、徽章或標籤在目標元素移動、縮放或旋轉時始終保持錨定：

```ebi-signature
Attach(
    target: Element,
    child: Element,
    at: List<Percent, 2> = [50%, 50%],
    origin: List<Percent, 2> = [50%, 50%],
    offset: List<Length, 2> = [0pt, 0pt]
): Element
```

`Attach(card, badge, at=[50%, 0%], origin=[50%, 100%], offset=[0pt, -6pt])` 會依 `card` 經版面配置與旋轉後的軸對齊邊界（不含溢出子元素），將 `badge` 的底部中央置於 `card` 頂部中央上方 6 點處，並同時掛載兩個元素。請將 `child.position` 維持為零，改以動畫驅動 `offset` 實現相對移動。若想觀看結合 `Attach` 與平移 2D 攝影機的即時示範，請參閱[2D 與 3D 場景](elements/scenes.md#2d-scenes-and-cameras)。

若要在掛載前檢查靜態初始版面配置幾何資訊（不含動畫軌道）：

| 函式 | 回傳值 |
| --- | --- |
| `element_bounds(item, within=group)` | 相對於畫布中心的 `{min, max}` 座標點。 |
| `element_anchor(item, at=[50%, 50%], within=group)` | 位於 `item` 邊界上指定百分比錨點的座標。 |
| `local_to_world(item, point, within=group)` | 將 `item` 的區域座標（`Box` 以左上角為原點）對應至畫布座標。 |
| `world_to_local(item, point, within=group)` | 從畫布座標反向對應至 `item` 的區域座標。 |

省略 `within` 時，會單獨對 `item` 進行版面配置。
