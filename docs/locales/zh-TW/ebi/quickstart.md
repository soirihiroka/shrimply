# 快速入門

Ebi（**Expression-based Interpreter**）是 Shrimply 用於程序化動態圖形與屬性運算式的語言。

```ebi-demo-open
let remote_fonts = reflect(false, label="Remote font")
let sans = remote_fonts ? Font(["Noto Sans JP", "sans-serif"]) : Font(["sans-serif"])
let greeting = reflect("Hello World")
let title = <Text font={sans} font_size={72pt} font_weight={650} fill="light1">{greeting}</Text>

let seed = 51

fn launch_position(rng: Random): List<Percent, 2> {
    let side = rng.choose(0, [-1, 1])
    let x = rng.integer(1, min = 30, max = 55) * 1%
    let offscreen_y = 120%
    return [side * x, offscreen_y]
}

let blue_rng = Random(seed)
let orange_rng = Random(seed + 1)
let paper_rng = Random(seed + 2)
let green_rng = Random(seed + 3)
let eggshell_rng = Random(seed + 4)
let blue_start = launch_position(blue_rng)
let orange_start = launch_position(orange_rng)
let paper_start = launch_position(paper_rng)
let green_start = launch_position(green_rng)
let eggshell_start = launch_position(eggshell_rng)

let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("blue1").alpha(32%))
let paper = Material.paper(color = Color("light2"), grain = 0.7)
let eggshell = Material.eggshell(color = Color("purple1"))
let marble = Material.marble(color = Color("green1"), vein = Color("green5"), contrast = 0.65, scale = 0.7)
let hatches = Material.hatches(color = Color("orange5").alpha(80%))
let rest_radius = 40pt
mut tonal_radius = rest_radius
let blue = <Box position={blue_start} w-126 h-126 rounded-32 corner_style="continuous" material={glass}
    x_align={Align.Center} y_align={Align.Center}/>
let orange = <Box position={orange_start} w-150 h-84 radius={tonal_radius}
    fill="orange1" material={hatches} rotation={-24deg} x_align={Align.Center} y_align={Align.Center}/>
let sheet = <Box position={paper_start} w-114 h-66 rounded-2 material={paper}
    rotation={24deg} x_align={Align.Center} y_align={Align.Center}/>
let green = <Box position={green_start} w-96 h-96 rounded-full material={marble}
    x_align={Align.Center} y_align={Align.Center}/>
let painted = <Box position={eggshell_start} w-92 h-68 rounded-10 material={eggshell}
    x_align={Align.Center} y_align={Align.Center}/>

let shapes = [painted, orange, sheet, green]
shapes.fade_out(duration = 0s)
# Draw the lens above the shapes and keep the title above the lens.
blue.fade_out(duration = 0s)

title.write(duration = 800ms)
wait(550ms)
title.edit("Hello Ebi!", animation = "type", duration = 550ms)

wait(100ms)
if remote_fonts {
    let fonts = [
        Font(["Lobster", "sans-serif"]),
        Font(["Playfair Display", "serif"]),
        Font(["Bricolage Grotesque", "sans-serif"]),
        Font(["Rubik", "sans-serif"])
    ]
    for font in fonts {
        title.edit(font = font)
        wait(100ms)
    }
    title.edit(font = sans)
} else {
    wait(400ms)
}
wait(80ms)

let longest_flight = 880ms
let stagger = 80ms

fn toss(shape: Element, start: List<Percent, 2>, rng: Random, delay: Duration): Animation {
    let flight = rng.integer(3, min = 720, max = longest_flight / 1ms) * 1ms
    let end_x = -start[0] * rng.integer(4, min = 7, max = 11) / 10
    let apex = rng.number(5, min = -32%, max = -15%)
    let turn = rng.number(6, min = -100deg, max = 100deg)
    # Short time handles leave more of the flight near the apex.
    let distance = end_x - start[0]
    let handle_time = flight / 16
    let lift = (apex - start[1]) * 4 / 3
    let path = Curve(keys = [
        Keyframe(time = 0s, value = start, tangents = "manual",
            handle_out = {
                time = handle_time,
                value = [distance / 4, lift]
            }),
        Keyframe(time = flight, value = [end_x, start[1]], tangents = "manual",
            handle_in = {
                time = -handle_time,
                value = [-distance / 8, lift]
            })
    ])
    return <Animation offset={delay}>
        {shape.fade_in(duration = 0s)}
        {shape.move_to(path)}
        {shape.rotate_to(turn, duration = flight, ease = "linear")}
        <Animation offset={flight}>
            {shape.fade_out(duration = 0s)}
        </Animation>
    </Animation>
}

<Animation duration={longest_flight + 3 * stagger}>
    {toss(painted, eggshell_start, eggshell_rng, 0ms)}
    {toss(orange, orange_start, orange_rng, stagger)}
    {toss(sheet, paper_start, paper_rng, 2 * stagger)}
    {toss(green, green_start, green_rng, 3 * stagger)}
    {toss(blue, blue_start, blue_rng, 2 * stagger)}
    <Animation offset={stagger} flow="sequence">
        {animate(tonal_radius, to = 12pt, duration = 230ms)}
        {animate(tonal_radius, to = rest_radius, duration = 430ms)}
    </Animation>
</Animation>
wait(290ms)
title.uncreate(duration = 700ms)
wait(200ms)
```

## 在 Playground 中試試看

- 使用 **Greeting** 控制項變更開場文字，或編輯 `title.edit("Hello Ebi!", ...)` 中的取代字串。
- 切換 **Remote font** 以下載並輪替標題所使用的網頁字型。
- 變更 `seed` 以產生一組不同但可重現的發射方向、弧線與旋轉。
- 調整 `glass` 中 `Color("blue1").alpha(32%)` 的不透明度，以改變藍色透鏡對後方經過形狀的著色強度。

## 這個場景使用的功能

- **反射輸入與動畫變數：** `reflect(...)` 會將 **Remote font**（帶有明確的 `label`）與 **Greeting**（從變數名稱 `greeting` 自動加上標籤）公開給 Playground 與 Shrimply 的檢查器，而 `mut tonal_radius` 則在飛行途中驅動橘色形狀的圓角半徑。請參閱[變數](variables.md)。
- **決定性隨機性：** `Random(seed)` 會在多次算繪之間產生可重現的位置、持續時間與旋轉角度。請參閱[隨機值](types.md#random-values)。
- **元素與表面材質：** `<Text>` 與 `<Box>` 元素將 XML 標籤語法與 `Material.glass`、`Material.hatches`、`Material.paper`、`Material.eggshell` 及 `Material.marble` 結合使用。請參閱[表面材質](elements/box.md#surface-materials)。
- **曲線與時間軸組合：** `toss(...)` 會建立由 `Keyframe` 組成的手動切線 `Curve`，並回傳一個在固定時間區間內以平行錯開方式執行的可重用 `<Animation>` 群組。請參閱[曲線](types/curves.md)與[動畫](animation.md)。

## 在 Shrimply 中使用

將指令碼儲存為 `hello.ebi` 並拖曳到影片軌道上。儲存檔案會自動重新載入片段，且反射輸入會出現在檢查器中。若要從終端機檢查或算繪場景，請參閱 [Ebi CLI](cli.md)。

## 接下來看什麼

1. [語法](syntax.md) — 陳述式、條件式、`match`、迴圈、模組與 XML 標籤呼叫。
2. [變數](variables.md) — `let`、`mut`、`sig` 與 `reflect(...)` 輸入。
3. [函式](functions.md) — 能力、部分套用、守衛子句與 GPU 函式。
4. [資料型別](types.md) — 單位、集合、DataFrame、SQL、顏色、曲線與紋理。
5. [元素](elements.md)與[動畫](animation.md) — 版面配置、媒體、圖表、3D 場景與時間軸組合。
