# 形狀與圖示

## 向量路徑

使用 `Path` 可繪製折線、圓弧與封閉向量形狀。每個線段都從前一個線段的終點開始：`{to = [x, y]}` 繪製直線，`{center = [cx, cy], sweep = angle}` 則以 `center` 為圓心掃過一段圓弧（正角度為順時針方向；`360deg` 會繪製完整圓形）。

```ebi-demo-open
mut turn = 0.25

let ribbon = Path(
    position = [-145pt, 0pt],
    start = [-38pt, 34pt],
    segments = [
        { to = [-38pt, -12pt] },
        { center = [-19pt, -12pt], sweep = 180deg },
        { to = [0pt, 12pt] },
        { center = [19pt, 12pt], sweep = -180deg },
        { to = [38pt, -34pt] },
    ],
    width = 6pt,
    cap = "round",
    fill = LinearGradient(
        angle = 35deg,
        stops = [{ offset = 0, color = Color("blue2") }, { offset = 1, color = Color("green2") }]
    )
)

let arch = Path(
    position = [0pt, 0pt],
    start = [-32pt, 34pt],
    segments = [
        { to = [-32pt, -2pt] },
        { center = [0pt, -2pt], sweep = 180deg },
        { to = [32pt, 34pt] },
    ],
    closed = true,
    fill = LinearGradient(
        angle = 135deg,
        stops = [{ offset = 0, color = Color("purple2") }, { offset = 1, color = Color("purple4") }]
    )
)

let track = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }],
    closed = true,
    width = 6pt,
    fill = Color("dark2")
)
let sweep = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }, { center = [0pt, 0pt], sweep = 120deg }],
    width = 6pt,
    cap = "round",
    progress = turn,
    span = 0.25,
    fill = Color("orange3")
)

arch
track
sweep
<Animation>
    <Animation flow="sequence">
        {ribbon.create(duration = 1s)}
        {wait(400ms)}
        {ribbon.uncreate(duration = 1s)}
    </Animation>
    <Animation flow="sequence">
        {arch.scale_to(1.12, duration = 1.2s, ease = "smootherstep")}
        {arch.scale_to(1, duration = 1.2s, ease = "smootherstep")}
    </Animation>
    {animate(turn, to = 1, duration = 2.4s, ease = "linear")}
</Animation>
```

- 開放路徑預設使用 `1pt` 筆畫（`width=1pt`）。封閉路徑（`closed=true`）會將終點連回 `start` 並填滿內部，除非明確指定筆畫寬度 `width`。
- `cap` 接受 `"butt"`（預設）、`"round"` 或 `"square"`；`join` 接受 `"round"`（預設）、`"bevel"` 或 `"miter"`。
- 在任何帶筆畫的 `Path` 上，`progress`（`0..1`，預設 `1`）會依路徑長度比例定位前端端點，而 `span`（`0..1`，預設 `1`）會限制其後方可見軌跡的長度。
- 可使用[顏色或線性漸層](../graphics.md)為路徑設定樣式，並搭配 `create()`、`write()` 與 `transform_to(...)` 等[動畫方法](../animation.md#animation-methods)進行動畫處理。若要透過二維映射函式扭曲座標網格與折線，請參閱[可變形網格與路徑](../charts/functions-and-data.md#deformable-grids-and-paths)。

## 運動軌跡

`TracedPath(marker, window=850ms)` 會繪製一條可任意跳轉檢視的軌跡，追蹤 `marker.position` 最近 `window` 時間內的移動（預設 `1s`）。請在軌跡之後掛載 `marker`，以將其繪製在最上方：

```ebi-scene
../scenes/traced_path.ebi
```

- 將標記置中對齊（`x_align={Align.Center}`、`y_align={Align.Center}`），為 `position` 使用點座標，並將兩個元件都放在頂層，或置於同一個固定大小的 `Box` 中並為標記加上 `absolute`（請讓兩者都保持在即時 `sig` 清單之外）。
- 提高 `samples`（預設 `64`）可呈現更緊密的彎道，並使用 `width`、`fill`、`opacity`、`cap` 與 `join` 設定筆畫樣式。

## 圖示

使用 `Icon` 可算繪 Ebi 內建圖示目錄中的可縮放向量圖稿，並以 `fill` 或[漸層工具](../graphics.md#linear-gradients)著色：

```ebi-demo-open
mut folder_size = 56pt

let folder = <Icon
    name="document-open-symbolic"
    set="adw"
    width={folder_size}
    fill="blue2"
    position={[-135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let mail = <Icon
    name="mail"
    set="fluent"
    variant="filled"
    w-56
    fill="light1"
    position={[0pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let star = <Icon
    name="star"
    set="material"
    variant="rounded"
    w-60
    bg-linear-to-br
    from-yellow1
    to-orange3
    position={[135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>

folder
mail
star

<Animation>
    <Animation flow="sequence">
        <Animation>
            {folder.shift([0pt, -28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(-14deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 84pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
        {wait(200ms)}
        <Animation>
            {folder.shift([0pt, 28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(0deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 56pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
    </Animation>
    <Animation flow="sequence" padding_start={250ms}>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 450ms, ease = "smootherstep")}
            {mail.scale_to(0.85, duration = 450ms, ease = "smootherstep")}
        </Animation>
        <Animation>
            {mail.shift([0pt, -48pt], duration = 650ms, ease = "spring")}
            {mail.scale_to(1.32, duration = 650ms, ease = "spring")}
            {mail.fill_to(Color("green2"), duration = 650ms)}
        </Animation>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 550ms, ease = "smootherstep")}
            {mail.scale_to(1, duration = 550ms, ease = "smootherstep")}
            {mail.fill_to(Color("light1"), duration = 550ms)}
        </Animation>
    </Animation>
    <Animation padding_start={450ms}>
        <Animation flow="sequence">
            <Animation>
                {star.shift([0pt, -26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1.4, duration = 750ms, ease = "smootherstep")}
            </Animation>
            <Animation>
                {star.shift([0pt, 26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1, duration = 750ms, ease = "smootherstep")}
            </Animation>
        </Animation>
        {star.rotate_to(360deg, duration = 1.5s, ease = "smootherstep")}
    </Animation>
</Animation>
```

| `set` | 目錄 | `variant` |
| --- | --- | --- |
| `"adw"`（預設） | Adwaita 與 GNOME Icon Development Kit | `"symbolic"`（`name` 的 `-symbolic` 後綴可省略） |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"`（預設）、`"filled"`、`"light"` |
| `"material"` | Google Material Symbols | `"outlined"`（預設）、`"rounded"`、`"sharp"`、`"outlined-filled"`、`"rounded-filled"`、`"sharp-filled"` |

僅設定單一尺寸（`width` 或 `height`）即可依比例縮放，若同時設定兩者，則會在維持長寬比的情況下將圖示置中於該方框內。您也可以呼叫 `Icon("search", set="material", width=24pt, fill=Color("blue2"))`。
