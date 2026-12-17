# レイアウト

`Box` は Ebi の汎用レイアウトコンテナであり、角丸長方形です。フレックスボックスフローで子要素を配置し、はみ出したコンテンツのクリップとスクロールを行い、タイポグラフィ・オーバーフロー・サイズ設定ユーティリティを[テキストとフォント](layout/text.md)、[コード](code.md)、[数式（TeX）](layout/tex.md)と共有します。

ボックスの表面仕上げ（`Material.*`）や GPU ピクセル `Effect` については、[マテリアルとエフェクト](graphics/materials-and-effects.md)を参照してください。同じフローモデルを使ってアクションを時間軸上に配置するには、[アニメーション](animation.md)を参照してください。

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


## 子要素の配置

素の `Box` は透明で、利用可能な幅いっぱいに広がり、子要素を縦に積み重ねます。`flex-row`（または `flex`）を追加すると水平フレックスフローに、`flex-col` を追加すると垂直フレックスフローに切り替わります。幅を明示しないフレックスコンテナはコンテンツに合わせて縮小するため、親要素の幅いっぱいに広げたい場合は `w-full` を追加します。

| ユーティリティまたは属性 | 効果 |
| --- | --- |
| `flex-row`（`flex`）、`flex-col` | 水平または垂直のフレックス方向（`flex_direction`）。 |
| `gap-8`、`p-16` | 子要素間の間隔（`gap`）またはボックス内の余白（`padding`）。 |
| `items-start`、`items-center`、`items-end` | 交差軸方向の揃え（`align={Align.Center}`）。 |
| `justify-start`、`justify-center`、`justify-end`、`justify-between`、`justify-around` | 主軸方向の配置（`justify={Justify.SpaceBetween}`）。 |
| `grow`、`grow-0`、`shrink`、`shrink-0`、`basis-80`、`flex-1`、`flex-none` | 主軸方向の伸長・縮小・基準サイズ（`flex_grow`、`flex_shrink`、`flex_basis`）。 |
| `flex-wrap` | スペースが足りなくなったときに子要素を次の行へ折り返す（`wrap=true`）。 |

## サイズ、揃え、配置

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

- `w-240` と `h-100` はポイント単位でサイズを設定します。`w-full` と `h-full` は親のコンテンツボックス（最上位ではキャンバス）の `100%` に広がります。フレックス行内で縮小を防ぎたい場合は `shrink-0` を追加します。`w-28%` のようなパーセントユーティリティもタグ上で直接使用できます。
- `x_align={Align.Center}` や `y_align={Align.End}` は要素をスロット内で基準揃えにし、`position={[x, y]}` は長さまたはパーセントで位置をずらします。
- `absolute`（`position_mode="absolute"`）は親のフロー内でスペースを確保せずに要素を重ねて配置します（デフォルトは `relative`）。
- `bg(Color("dark5"))`（リアクティブな `sig` カラーも可）を呼び出してシーンの背景色を設定します。Shrimply で下位トラックの上に透過合成するには `bg(Color("transparent"))` を使用します。

## スタイルユーティリティ

XML タグでは、型付き要素パラメータへ直接展開される簡潔なユーティリティ属性を使用できます。明示的な `name={value}` 属性は常にユーティリティのデフォルトを上書きします。

| カテゴリ | ユーティリティ | 展開先 |
| --- | --- | --- |
| サーフェスプリセット | `card`、`raised`、`pill`、`suggested`、`destructive` | 事前設定済みの `radius`・`fill`・`padding`（`card` = `card_bg_dark` 上の 12pt 角丸・パディング、`pill` = 完全な角丸 + 8pt パディング）。 |
| 角丸の半径 | `rounded-none`、`rounded-sm`（4pt）、`rounded`（8pt）、`rounded-lg`（12pt）、`rounded-xl`（18pt）、`rounded-full`、`rounded-N` | ポイント単位の `radius`（または `"full"`）。`Box` の `corner_style="continuous"` と組み合わせるとスーパー楕円（スクワークル）角丸になります。 |
| 塗りとグラデーション | `bg-COLOR`、`bg-linear-to-{t,tr,r,br,b,bl,l,tl}` + `from-*` / `via-*` / `to-*` | 単色の `fill` または `LinearGradient`。[色とグラデーション](graphics.md#linear-gradients)を参照してください。 |
| 枠線 | `border`（1pt）、`border-N`、`border-COLOR` | ポイント単位の `border_width` と `border_color`。 |
| サイズと余白 | `w-N`、`w-N%`、`w-full`、`h-N`、`h-N%`、`h-full`、`basis-N`、`p-N`、`gap-N` | `width`、`height`、`flex_basis`、`padding`、`gap`。 |
| タイポグラフィ | `text-sm`（12pt）、`text-base`（16pt）、`text-lg`（20pt）、`text-xl`（24pt）、`title`（32pt）、`text-COLOR` | `font_size` とテキストの `fill`。[テキストとフォント](layout/text.md)を参照してください。 |
| 折り返しとオーバーフロー | `whitespace-*`、`wrap-*`、`overflow-*`、`overflow-x-*`、`overflow-y-*` | テキストの折り返しとスクロールクリップの規則。 |

## オーバーフローとスクロール

`Box` に `overflow`（または `overflow_x` と `overflow_y`）を設定すると、子要素をクリップしてスクロール位置をアニメーションできます。

- `"auto"`：コンテンツがはみ出したときのみスクロールバーを表示
- `"scroll"`：常にスクロールバーを表示
- `"hidden"`：コンテンツをクリップし、スクロールバーなしでプログラムからスクロール
- `"visible"`：子要素がボックスの外にはみ出すのを許可（両軸とも `"visible"` にする必要あり）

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

両軸には `to`、単一軸には `x` または `y`、[コード](code.md)ブロックでは `line` / `range`（1 始まりの行番号）を渡します。複数のビューに `scroll={offset}` をバインドし、`animate(...)` で `offset` をアニメーションさせると同期スクロールできます。

## アタッチメントとレイアウトクエリ

移動・リサイズ・回転する別の要素に吹き出し・バッジ・ラベルを固定し続けるには `Attach` を使用します。

```ebi-signature
Attach(
    target: Element,
    child: Element,
    at: List<Percent, 2> = [50%, 50%],
    origin: List<Percent, 2> = [50%, 50%],
    offset: List<Length, 2> = [0pt, 0pt]
): Element
```

`Attach(card, badge, at=[50%, 0%], origin=[50%, 100%], offset=[0pt, -6pt])` は、レイアウトと回転後の軸平行バウンディングボックス（はみ出した子要素は除く）を基準に、`badge` の下中央を `card` の上中央から 6 ポイント上に配置し、両要素をマウントします。相対移動を行いたい場合は `child.position` をゼロのままにして `offset` をアニメーションさせます。`Attach` とパンする 2D カメラを組み合わせたライブデモは、[2D および 3D シーン](elements/scenes.md#2d-scenes-and-cameras)を参照してください。

マウント前の静的な初期レイアウトジオメトリ（アニメーショントラックを除く）を取得するには、次の関数を使用します。

| 関数 | 戻り値 |
| --- | --- |
| `element_bounds(item, within=group)` | キャンバス中央を基準とした `{min, max}` 点。 |
| `element_anchor(item, at=[50%, 50%], within=group)` | `item` の境界上のパーセントアンカー位置にある点。 |
| `local_to_world(item, point, within=group)` | `item` のローカル座標（`Box` では左上原点）をキャンバス座標へ変換。 |
| `world_to_local(item, point, within=group)` | キャンバス座標から `item` のローカル座標への逆変換。 |

`within` を省略すると、`item` を単独でレイアウトします。
