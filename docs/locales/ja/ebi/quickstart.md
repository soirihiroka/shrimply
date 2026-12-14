# クイックスタート

Ebi（**Expression-based Interpreter**）は、プロシージャルなモーショングラフィックスやプロパティ式のための Shrimply の言語です。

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

## プレイグラウンドで試す

- **Greeting** コントロールを使って冒頭のテキストを変更するか、`title.edit("Hello Ebi!", ...)` 内の置換文字列を編集してみてください。
- **Remote font** を切り替えて、Web フォントをダウンロードしタイトルに順番に適用してみてください。
- `seed` を変更して、再現可能な別の発射方向・軌道・回転の組み合わせを生成してみてください。
- `glass` の `Color("blue1").alpha(32%)` のアルファ値を調整して、青いレンズが後ろを通過する図形をどの程度強く色づけるかを変えてみてください。

## このシーンで使われている機能

- **リフレクト入力とアニメーション変数：** `reflect(...)` により **Remote font**（明示的な `label` 付き）と **Greeting**（変数名 `greeting` から自動的にラベル付け）がプレイグラウンドと Shrimply のインスペクターに公開され、`mut tonal_radius` が移動中のオレンジ色の図形の角丸半径を駆動します。[変数](variables.md) を参照してください。
- **決定論的ランダム性：** `Random(seed)` により、レンダリング間で再現可能な位置・長さ・回転が生成されます。[ランダム値](types.md#random-values) を参照してください。
- **要素と表面マテリアル：** `<Text>` 要素と `<Box>` 要素が XML タグ構文と `Material.glass`、`Material.hatches`、`Material.paper`、`Material.eggshell`、`Material.marble` を組み合わせています。[表面マテリアル](elements/box.md#surface-materials) を参照してください。
- **カーブとタイムライン構成：** `toss(...)` は手動タンジェントを持つ `Keyframe` の `Curve` を構築し、固定ウィンドウ内で並列に時差配置された再利用可能な `<Animation>` グループを返します。[カーブ](types/curves.md) と [アニメーション](animation.md) を参照してください。

## Shrimply で使う

スクリプトを `hello.ebi` として保存し、ビデオトラックにドラッグしてください。ファイルを保存するとクリップが自動的に再読み込みされ、リフレクトされた入力がインスペクターに表示されます。ターミナルからシーンをチェックまたはレンダリングするには、[Ebi CLI](cli.md) を参照してください。

## 次のステップ

1. [構文](syntax.md) — 文、条件分岐、`match`、ループ、モジュール、XML タグ呼び出し。
2. [変数](variables.md) — `let`、`mut`、`sig`、`reflect(...)` 入力。
3. [関数](functions.md) — ケーパビリティ、部分適用、ガード付き節、GPU 関数。
4. [データ型](types.md) — 単位、コレクション、DataFrame、SQL、色、カーブ、テクスチャ。
5. [要素](elements.md) と [アニメーション](animation.md) — レイアウト、メディア、チャート、3D シーン、タイムライン構成。
