# アニメーション

Ebiは、[Box](elements/box.md)が空間的に要素を配置するのと同じように、時間軸に沿ってアニメーションを配置します。`Animation` は子要素のスケジュールを管理します。`gap`、`padding`、`margin` には `250ms` のような時間（デュレーション）を指定しますが、図形の位置には引き続きポイントやパーセンテージを使用します。

```ebi-demo-open
fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} font_weight={650} fill="light1" position={[x, 37%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let rise = [0%, -44%]
let fall = [0%, 44%]

fn bob(item: Element, leg: Duration): Animation {
    return <Animation flow="sequence">
        {item.shift(rise, duration=leg, ease="smootherstep")}
        {item.shift(fall, duration=leg, ease="smootherstep")}
    </Animation>
}

fn square(x: Percent, color: Color): Element {
    return <Box w-32 h-32 rounded-6 fill={color} position={[x, 16%]}
        x_align={Align.Center} y_align={Align.Center} />
}

let blue = square(-33%, Color("blue3"))
let violet = square(-11%, Color("purple3"))
let orange = square(11%, Color("orange2"))
let green = square(33%, Color("green3"))

<Animation>
    {caption(-33%, "Parallel")}
    {caption(-11%, "Sequence")}
    {caption(11%, "Offset")}
    {caption(33%, "Repeat")}
    {blue}{violet}{orange}{green}
</Animation>

<Animation duration={3s}>
    <Animation flow="parallel">
        {bob(blue, 950ms)}
        {blue.rotate_to(180deg, duration=1.9s, ease="linear")}
    </Animation>
    <Animation flow="sequence" padding={150ms} gap={180ms}>
        {violet.shift(rise, duration=650ms, ease="smootherstep")}
        <Animation margin_start={150ms}>
            {violet.rotate_to(180deg, duration=650ms, ease="linear")}
        </Animation>
        {violet.shift(fall, duration=650ms, ease="smootherstep")}
    </Animation>
    <Animation position_mode="absolute" offset={750ms}>
        {bob(orange, 650ms)}
    </Animation>
    {bob(green, 350ms).repeat(4)}
</Animation>
```

青と紫の正方形には、それぞれ個別の移動アクションと回転アクションが設定されています。青の正方形は上下に揺れながら同時に回転します。紫の正方形は上昇し、ギャップと回転の開始側マージンを合わせた時間だけ停止し、その場で回転してから元の位置に戻ります。オレンジの正方形は `750ms` から開始し、緑の正方形は短いサイクルを4回実行します。紫の正方形の `gap` を `0ms` に、またはオレンジの正方形の `offset` を `1s` に変更してみてください。

## フローと間隔

| 制御 | タイムラインへの効果 |
| --- | --- |
| `flow="parallel"` | デフォルトの動作で、子要素を同時に実行します。各子要素は独自のデュレーションを持ちます。自動サイズ調整されたグループは、フロー内で最も長いスパンに自身のパディングを加えた長さになります。 |
| `flow="sequence"` | 子要素を順番に再生します。トップレベルのアニメーション文も順番に再生されます。 |
| `gap` | シーケンス内の隣接する子要素の間に時間を挿入します。 |
| `padding`, `padding_start`, `padding_end` | グループの開始時と終了時に時間を確保します。`padding` は両側を設定し、片側専用の属性で上書きできます。 |
| `margin`, `margin_start`, `margin_end` | 親のフロー内で子要素の前後に時間を確保します。`margin` は両側を設定します。 |
| `wait(500ms)` | 子要素またはトップレベルの文として明示的な一時停止を追加します。 |

2つのフローを入れ子にすることで、1つの並列（parallel）グループ内に独立したシーケンスを構築できます。デモでは、青の正方形の上下移動が1つのシーケンスを形成し、その横で回転が同時に実行されています。

## 固定デュレーション内での配置

グループの `duration` を設定して時間枠（タイムウィンドウ）を与えます。パディング、ギャップ、マージンを除いたその枠内の余白時間を配分するには、`justify` を使用します。以下の各正方形は、すべて同じ上昇・復帰の動きと3秒間の枠を持っています。

```ebi-demo-open
type Alignment = "start" | "center" | "end" | "between" | "around" | "evenly"

fn compare(x: Percent, mode: Alignment): Animation {
    let tile = <Box w-22 h-22 rounded-5 bg-blue3 position={[x, 20%]}
        x_align={Align.Center} y_align={Align.Center} />
    return <Animation>
        <Text font_size={10pt} fill="light1" position={[x, 39%]}
            x_align={Align.Center} y_align={Align.Center}>{mode}</Text>
        {tile}
        <Animation flow="sequence" duration={3s} justify={mode}>
            {tile.shift([0%, -50%], duration=550ms, ease="smootherstep")}
            {tile.shift([0%, 50%], duration=550ms, ease="smootherstep")}
        </Animation>
    </Animation>
}

<Animation>
    {compare(-40%, "start")}
    {compare(-24%, "center")}
    {compare(-8%, "end")}
    {compare(8%, "between")}
    {compare(24%, "around")}
    {compare(40%, "evenly")}
</Animation>
```

- `start`、`center`、`end` は、シーケンスを1つのブロックとして配置します。並列フローでは、`center` と `end` は各子要素を時間枠に対して個別に揃えます。
- `between` はすべての余白時間を移動の間に配置するため、この正方形が最も長く上部に留まります。
- `around` は外側の端に、移動間のスペースの半分の余白時間を与えます。`evenly` はすべてのスペースに同じ割合を割り当てます。

## グループのサイズ調整、オフセット、クリッピング

| 制御 | タイムラインへの効果 |
| --- | --- |
| `duration="auto"` | デフォルトです。グループのフロー内にある子要素を計測して決まります。 |
| `duration="match_parent"` | パディングと子要素のマージンを除いた、制約された親のコンテンツデュレーションを使用します。親には固定のデュレーション、またはさらにその親から解決されるデュレーションを指定してください。 |
| `offset` | スケジュールされた開始時刻から子要素を前後にずらします。相対配置の子要素は、シーケンス内の元のスロットを維持します。 |
| `position_mode="absolute"` | 親のコンテンツ開始位置に自身のオフセットと開始側マージンを加えた位置に子要素を配置します。親のフロー内では時間を消費しません。 |
| `overflow="hidden"` | デフォルトです。子要素のアクションをグループの時間枠でクリップします。クリップされた移動は、境界に達した時点の値を保持します。 |
| `overflow="visible"` | 囲んでいる上位の時間制限の範囲内で、グループの時間枠を超えて子要素を実行し続けさせます。 |

青の正方形はパディングを含めた時間枠全体を使って上下に移動します。紫の正方形の上昇はシーケンス内で `250ms` 早く開始され、復帰は元の開始時刻を維持します。オレンジの正方形は、グループの終了時に下降の途中で停止します。緑の正方形はグループがオーバーフローを許可しているため、同じ移動を最後まで完了します。

```ebi-demo-open
fn marker(x: Percent, color: Color): Element {
    return <Box w-30 h-30 rounded-6 fill={color} position={[x, 18%]}
        x_align={Align.Center} y_align={Align.Center} />
}

fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} fill="light1" position={[x, 39%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let blue = marker(-33%, Color("blue3"))
let purple = marker(-11%, Color("purple3"))
let orange = marker(11%, Color("orange2"))
let green = marker(33%, Color("green3"))
let rise = [0%, -46%]
let fall = [0%, 46%]

fn round_trip(item: Element, clipping: "hidden" | "visible"): Animation {
    return <Animation flow="sequence" duration={1.5s} overflow={clipping}>
        {item.shift(rise, duration=1s, ease="linear")}
        {item.shift(fall, duration=1s, ease="linear")}
    </Animation>
}

<Animation>
    {caption(-33%, "Fill time")}
    {caption(-11%, "Start early")}
    {caption(11%, "Clip")}
    {caption(33%, "Overflow")}
    {blue}{purple}{orange}{green}
</Animation>

<Animation duration={3s} padding={250ms}>
    <Animation duration="match_parent" target={blue}>
        <MoveTo to={Curve(points=[[-33%, 18%], [-33%, -28%], [-33%, 18%]])}
            duration="match_parent" ease="linear" />
    </Animation>
    <Animation flow="sequence" padding_start={250ms} gap={150ms}>
        <Animation offset={-250ms}>
            {purple.shift(rise, duration=750ms, ease="linear")}
        </Animation>
        {purple.shift(fall, duration=750ms, ease="linear")}
    </Animation>
    {round_trip(orange, "hidden")}
    {round_trip(green, "visible")}
</Animation>
```

## プランの再利用と繰り返し

`Animation` を変数に代入するか関数から返し、再生したい場所に配置します。デモの `bob` はシーケンスを返します。`bob(green, 350ms).repeat(4)` は、他のオブジェクトと並行してそれを4回再生します。正の有限サイクルを実行し続けるには `.repeat(forever)` を使用します。囲んでいる固定の時間枠によって、無期限ループがクリップされることがあります。現在のフレームを無期限に保持するには `wait(forever)` を使用します。

## アニメーションメソッド

これらのメソッドは、要素または要素のリストに対して呼び出します。アクションは開始時に対象を表示します。より早い段階でビジュアルを表示するには、その名前やXMLをスクリプト内に直接配置するか、`Animation` の子として配置します。必要に応じて `duration` と `ease` を設定してください。デフォルトのデュレーションは `300ms` です。移動のイージングのデフォルトは `"spring"` で、フェード、塗りつぶし、リビールのデフォルトは `"smootherstep"` です。

| メソッド | 効果 |
| --- | --- |
| `move_to([x, y])`, `shift([dx, dy])` | 位置を設定するか、オフセットを加算します。長さまたはパーセンテージを使用します。 |
| `rotate_to(angle)`, `scale_to(number)` | 回転または拡大縮小します。`Box` は解決されたレイアウト矩形の中心を軸に回転します。 |
| `fill_to(color)` | 塗りつぶしを変更します。 |
| `fade_in()`, `fade_out()` | 不透明度をアニメーション化します。 |
| `create()`, `uncreate()` | ベクターの輪郭を描画または消去します。 |
| `write()`, `unwrite()` | 輪郭をなぞって塗りつぶす、または消去します。 |
| `grow_from_center()`, `shrink_to_center()` | 固定サイズで中央に配置された回転なしの要素を拡大縮小します。 |
| `expand_x(origin=50%)`, `stretch_x_to(number, origin=50%)` | 原点から水平方向に表示（リビール）または伸縮します。 |
| `ripple()` | Box 上で[プレス時のリップル](elements/box.md#ripple-effects)を再生します。デフォルトのデュレーションは `825ms` です。 |

[ミュータブル変数](variables.md)を変更するには、`animate(input, to=value, duration=1s)` を使用します。[キーフレーム](types/curves.md)に沿ってアニメーションさせるには `curve=` を渡します。

## ビジュアルチェック

画面外に出た要素を検出するには `assert(inside_canvas(card), at=1s)` を使用します。その他の関係には、`above`、`below`、`left_of`、`right_of`、`contains`、`overlaps`、`disjoint`、`touches` があります。たとえば、`always(one.above(two))` はアニメーション全体をテストします。
