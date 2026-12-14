# Boxとレイアウト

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

ボックスのサイズが変化しても、`gap-10` により 1 行目のタイル間は 10 ポイントの間隔が保たれます。
`justify-between` は利用可能なスペースをタイル間に均等に配分します。
`justify-around` では、外側の余白はタイル間の余白の半分の幅になります。

伸長（growth）の例では、青と緑のタイルは `shrink-0` によって主軸方向のサイズを維持します。紫とオレンジのタイルはそれぞれ `basis-*` のサイズから始まり、スペースが不足すると縮小します。余白に余裕がある場合、オレンジは紫の 2 倍の追加スペースを占めます。これにより、行方向では幅が、列方向では高さが変化します。

アクションの再生タイミングをレイアウトするには、[アニメーション](../animation.md)を使用します。ギャップやパディングには時間（duration）を使用します。

## 子要素の配置

`Box` はデフォルトで透明であり、子要素を縦方向に積み重ねます。通常の `Box` は利用可能な幅いっぱいに広がり、高さは子要素に応じて決まります。横方向のフローには `flex-row` を、縦方向のフレックスフローには `flex-col` を使用します。幅を指定しないフレックスボックスは、利用可能な幅の範囲内でコンテンツに合うサイズになります。利用可能なスペース全体を満たすには `w-full` を追加します。

| よく使われる属性 | 効果 |
| --- | --- |
| `gap-8`, `p-16` | 子要素の間、またはコンテンツの周囲に余白を追加します。 |
| `items-start`, `items-center`, `items-end` | フローと交差する方向に子要素を整列します。 |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | フローに沿って子要素を配置・配分します。 |
| `grow`, `shrink`, `basis-80` | 子要素が利用可能なスペースをどのように使うかを制御します。 |
| `flex-wrap` | 子要素が収まりきらなくなったときに新しい行または列へ折り返します。 |

## 要素のサイズ設定と配置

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

最初のタイルは 66 ポイントの幅を維持します。2 番目のタイルは 48 ポイントの基準サイズ（basis）から始まり、余ったスペースに広がります。3 番目のタイルは行のコンテンツ幅の 28% から始まります。2 行目では、コンテナが狭くなると `flex-wrap` によってタイルが新しい行へ折り返されます。

ポイント単位でサイズを設定するには `w-240` や `h-100` を使用します。Tailwind と同様に、`w-full` は `width={100%}` の省略形です。パディングを除いた親要素のコンテンツ幅（トップレベル要素の場合はキャンバス幅）を基準にします。フレックス行（flex row）内では、兄弟要素とスペースを分け合うために縮小することがあります。アイテムが全幅を維持する必要がある場合は `shrink-0` を使用してください。

その他のパーセンテージを指定するには `width={60%}` を、親要素に設定された高さ全体を満たすには `h-full` を使用します。明示的な属性はユーティリティクラスより優先されます。

要素自体を整列するには `x_align={Align.Center}` または `y_align={Align.End}` を使用します。`position={[x, y]}` は位置をオフセットします。`absolute` を指定した子要素は、フロー内のスペースを占有せずに兄弟要素の上に重ねて配置できます。クリッピングとスクロールが可能なボックスについては、[スクロール](#scrolling)を参照してください。

## 表面マテリアル

`Box` には、通常のレイアウト属性に加えて `material` を指定できます。`corner_style="continuous"` を指定すると、各直線部分から角へのつながりが滑らかになります。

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

- `Material.glass` は同じレイヤー内で先に描画された内容をサンプリングし、背景を屈折させてぼかします。明るい縁取りと暗いベベルは、色付けされた背景の明るさに応じて変化します。`blur` にはガウスぼかしの標準偏差をポイント単位で、`refraction` には最大屈折量をポイント単位で設定します。強さを調整するにはティント（tint）のアルファ値を変更します。
- `Material.shader` はボックスの表面上で GPU 関数を直接実行します。バインドされた `sig` 引数により、シグナルの変化に応じてシェーダーが更新されます。`ShaderContext` のフィールドについては、[GPU 関数](../functions.md#gpu-functions)を参照してください。

### 紙（Paper）

`Material.paper` は滑らかな紙面上に細かな繊維と淡いグラデーションノイズを描画します。`color` で紙の基本色調を、`grain`（0〜1）で質感の強さを、`scale`（0.01〜100）でテクスチャの大きさを設定します。質感はボックスの移動や回転に合わせて追従します。

再現性のあるパターンにするには `seed` に整数を設定します。小数のシードを指定すると隣接するパターンがブレンドされます。下の青い紙では、`seed` を 0 から 2 へ往復させるアニメーションを行っています。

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

### エッグシェル（Eggshell）

`Material.eggshell` は細かな粒状の質感と、その下に柔らかな色調の変化を持たせた表面仕上げを施します。右側の見本には、隣の紙と同じ青色が使われています。エッグシェルでも、同じ `color`、`grain`、`scale` を指定できます。

### 大理石（Marble）

`Material.marble` は柔らかな石目模様（脈理）を描画します。`color` と `vein` のデフォルトは Adwaita の `light1` と `light5` です。`contrast` は 0〜1 の範囲で石目の強さを設定し、デフォルトは 0.35 です。`scale` は 0.01〜100 の範囲でパターンのサイズを設定し、値が大きいほど模様の間隔が広くなります。石目模様はボックスの移動や回転に固定されて追従します。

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

### ハッチング（Hatches）

`Material.hatches` はボックスの塗りつぶしの上に、細かなインクのストロークの束を重ねて描画します。デフォルトでは 100 ポイントあたり 50 本、太さ 0.45 ポイントのストロークが `45deg` 前後のさまざまな向きで配置されます。間隔を調整するには `density`、太さを調整するには `width`、束の大きさをスケーリングするには `length` を変更します。`roughness` は 0〜1 の範囲でストロークの向きのばらつきを設定します。単一方向のハッチングにするには `crosshatch = false` を設定します。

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

## リップルエフェクト

`box.ripple()` はボックス上に一時的な押下波紋エフェクトを再生します。デフォルトでは中央の `origin` から広がります。左上を指定するには `[0, 0]`、右下を指定するには `[1, 1]` を使用します。色を変更するには `tint` を設定し、縁のきらめきを取り除くには `grain=0` を設定します。

デフォルトの再生時間は `825ms` で、Android の `fast_out_slow_in` による押下とリニアなリリースで構成されます。両方のフェーズをスケーリングするには `duration` を設定し、エフェクト全体の波紋を制御するには `ease` を指定します。イージングには `"linear"` などの名前、または正規化された時間を 0〜1 の波紋の進行度へマッピングするスカラー [Curve](../types/curves.md) を指定できます。

## スクロール

`Box` に `overflow`（または `overflow_x` と `overflow_y`）を設定すると、子要素をクリッピングしてスクロール位置をアニメーションできます。

- `"auto"` — コンテンツがあふれたときにスクロールバーを表示します
- `"scroll"` — 常にスクロールバーを表示します
- `"hidden"` — コンテンツをクリッピングし、プログラムからスクロールします
- `"visible"` — 子要素がボックスの外側にはみ出すことを許可します（両軸とも `"visible"` である必要があります）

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

両軸には `to`、単一軸には `x` または `y`、そして [Code](../code.md) に対しては `line` / `range` を使用します（行番号は 1 から始まります）。複数のビューに `scroll={offset}` を設定し、`animate(...)` で `offset` をアニメーションさせると、それらを同期してスクロールできます。
