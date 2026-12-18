# 図形とアイコン

## ベクターパス

ポリライン、円弧、閉じたベクター図形を描くには `Path` を使用します。各セグメントは前のセグメントの終点から始まります。`{to = [x, y]}` は直線を描き、`{center = [cx, cy], sweep = angle}` は `center` を中心に円弧を描きます（正の角度は時計回り、`360deg` で完全な円を描きます）。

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

- 開いたパスはデフォルトで `1pt` のストローク（`width=1pt`）になります。閉じたパス（`closed=true`）は終点を `start` に戻して結び、明示的にストローク幅 `width` を指定しない限り内側を塗りつぶします。
- `cap` には `"butt"`（デフォルト）、`"round"`、`"square"` を、`join` には `"round"`（デフォルト）、`"bevel"`、`"miter"` を指定できます。
- ストローク描画された任意の `Path` では、`progress`（`0..1`、デフォルト `1`）で先端位置をパス長の割合として指定し、`span`（`0..1`、デフォルト `1`）でその後に続く可視軌跡の長さを制限できます。
- パスは[色や線形グラデーション](../graphics.md)でスタイル設定し、`create()`、`write()`、`transform_to(...)` などの[アニメーションメソッド](../animation.md#animation-methods)でアニメーションできます。2D マッピング関数で座標グリッドやポリラインを変形するには、[変形可能なグリッドとパス](../charts/functions-and-data.md#deformable-grids-and-paths)を参照してください。

## 運動軌跡

`TracedPath(marker, window=850ms)` は、`marker.position` の直近 `window` 分（デフォルト `1s`）をたどるシーク可能な軌跡を描画します。マーカーを上に描画するには、軌跡の後に `marker` をマウントします。

```ebi-scene
../scenes/traced_path.ebi
```

- マーカーを中央揃え（`x_align={Align.Center}`、`y_align={Align.Center}`）にし、`position` にポイント座標を指定したうえで、両方の要素をトップレベルまたは固定サイズの単一の `Box` 内に配置し、マーカーに `absolute` を付与します（どちらもライブ `sig` リストの外に置いてください）。
- 急なカーブには `samples`（デフォルト `64`）を増やし、`width`、`fill`、`opacity`、`cap`、`join` でストロークのスタイルを調整します。

## アイコン

Ebi に同梱されているアイコンカタログからスケーラブルなベクターアートワークを描画するには `Icon` を使用し、`fill` または[グラデーションユーティリティ](../graphics.md#linear-gradients)で着色します。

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

| `set` | カタログ | `variant` |
| --- | --- | --- |
| `"adw"`（デフォルト） | Adwaita および GNOME Icon Development Kit | `"symbolic"`（`name` の `-symbolic` 接尾辞は省略可） |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"`（デフォルト）、`"filled"`、`"light"` |
| `"material"` | Google Material Symbols | `"outlined"`（デフォルト）、`"rounded"`、`"sharp"`、`"outlined-filled"`、`"rounded-filled"`、`"sharp-filled"` |

片方の寸法（`width` または `height`）を指定すると縦横比を保って拡大縮小され、両方を指定すると縦横比を維持したままそのボックス内の中央に配置されます。`Icon("search", set="material", width=24pt, fill=Color("blue2"))` のように関数呼び出しも可能です。
