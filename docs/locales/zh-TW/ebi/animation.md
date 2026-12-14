# 動畫

Ebi 在時間上配置動畫的方式，就像 [Box](elements/box.md) 在空間中配置元素一樣。`Animation` 會排程其子項目。它的 `gap`、`padding` 和 `margin` 接受如 `250ms` 的時間長度，而形狀的位置仍使用點數或百分比。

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

藍色與紫色正方形各自擁有獨立的移動與旋轉動作。藍色正方形會同時上下起伏並旋轉。紫色正方形會先上升、暫停一段由間距（gap）加上旋轉前邊界（margin）組成的時間、原地旋轉，然後再降下來。橘色正方形會在 `750ms` 時開始，而綠色正方形則會執行四個短週期。試著將紫色正方形的 `gap` 改為 `0ms`，或將橘色正方形的 `offset` 改為 `1s`。

## 流程與間距

| 控制項 | 對時間軸的影響 |
| --- | --- |
| `flow="parallel"` | 預設情況下子項目會同時執行，各自擁有自己的時間長度。自動計算尺寸的群組會採用最長的流程內（in-flow）跨度加上其自身內距。 |
| `flow="sequence"` | 子項目依序播放。頂層的動畫陳述式也會依序播放。 |
| `gap` | 在序列中相鄰的子項目之間插入時間。 |
| `padding`、`padding_start`、`padding_end` | 在群組的開頭和結尾保留時間。`padding` 會同時設定兩側，而特定側的屬性可將其覆寫。 |
| `margin`、`margin_start`、`margin_end` | 在父項目的流程中為子項目周圍保留時間。`margin` 會同時設定兩側。 |
| `wait(500ms)` | 作為子項目或頂層陳述式新增明確的暫停。 |

將這兩種流程巢狀組合，即可在一個平行群組內建立獨立的序列。在範例中，藍色正方形的上升與下降動作構成一個序列，而它的旋轉則與之同時進行。

## 在固定時間長度內對齊工作

設定群組的 `duration` 以賦予其時間視窗。使用 `justify` 來分配該視窗內扣除內距、間距和邊界後的剩餘時間。下方的每個正方形都擁有相同的上升、返回動作與三秒的時間視窗。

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

- `start`、`center` 與 `end` 會將整個序列作為一個區塊來放置。在平行流程中，`center` 與 `end` 會各自將每個子項目對齊視窗。
- `between` 會將所有剩餘時間放在動作之間，因此該正方形停留在頂端的時間最長。
- `around` 會賦予外側邊緣相當於動作之間一半的剩餘時間。`evenly` 則會將剩餘時間平均分配給每個間隔。

## 調整群組尺寸、偏移與裁剪

| 控制項 | 對時間軸的影響 |
| --- | --- |
| `duration="auto"` | 預設值。測量群組中流程內子項目的時間長度。 |
| `duration="match_parent"` | 使用受限父項目在扣除內距與子項目邊界後的內容時間長度。請為父項目指定固定時間長度，或從其自身父項目解析而來的時間長度。 |
| `offset` | 將子項目從其預定開始時間提前或延後推移。相對位置的子項目仍會保留其在序列中的原始時段。 |
| `position_mode="absolute"` | 從父項目的內容起點加上其偏移量與前導邊界來放置子項目。它在父項目的流程中不佔用任何時間。 |
| `overflow="hidden"` | 預設值。將子項目動作裁剪至群組的時間視窗內。被裁剪的移動會停留在邊界處所達到的數值。 |
| `overflow="visible"` | 允許子項目超出群組的時間視窗繼續執行，但仍受外層任何時間限制的約束。 |

藍色正方形會花費整個含內距的視窗時間來上升與下降。紫色正方形的上升在其序列中提前 `250ms` 開始，而返回動作則保留原始的開始時間。橘色正方形在其群組結束時會凍結在下降到一半的位置。綠色正方形則能完成相同的移動，因為其群組允許溢位（overflow）。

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

## 重用與重複規劃

將 `Animation` 指派給變數或從函式回傳，然後放置在您想播放的位置。範例中的 `bob` 會回傳一個序列。`bob(green, 350ms).repeat(4)` 會將其與其他物件同時播放四次。使用 `.repeat(forever)` 可讓正數且有限的週期持續執行。固定的外層視窗可以裁剪無限迴圈。使用 `wait(forever)` 則可無限期保持當前影格。

## 動畫方法

對單一元素或元素清單呼叫這些方法。動作會在開始時顯示其目標。若想提早顯示視覺元素，請直接將其名稱或 XML 放在腳本中，或作為 `Animation` 的子項目。可視需要設定 `duration` 與 `ease`。預設時間長度為 `300ms`。移動動作預設為 `"spring"`，而淡入淡出、填色與顯示動畫預設為 `"smootherstep"`。

| 方法 | 效果 |
| --- | --- |
| `move_to([x, y])`、`shift([dx, dy])` | 設定位置或加上偏移量。可使用長度單位或百分比。 |
| `rotate_to(angle)`、`scale_to(number)` | 旋轉或縮放。`Box` 會以其解析後的版面矩形中心為軸心進行旋轉。 |
| `fill_to(color)` | 變更填色。 |
| `fade_in()`、`fade_out()` | 為不透明度製作動畫。 |
| `create()`、`uncreate()` | 繪製或擦除向量外框。 |
| `write()`、`unwrite()` | 描繪並填滿，或擦除外框。 |
| `grow_from_center()`、`shrink_to_center()` | 縮放固定尺寸、置中且未旋轉的元素。 |
| `expand_x(origin=50%)`、`stretch_x_to(number, origin=50%)` | 從原點水平展開顯示或縮放。 |
| `ripple()` | 在 Box 上播放[按壓波紋](elements/box.md#ripple-effects)。預設時間長度為 `825ms`。 |

使用 `animate(input, to=value, duration=1s)` 來變更[可變變數](variables.md)。傳入 `curve=` 即可透過[關鍵影格](types/curves.md)製作動畫。

## 視覺檢查

使用 `assert(inside_canvas(card), at=1s)` 來捕捉超出畫面的元素。其他關係還包含 `above`、`below`、`left_of`、`right_of`、`contains`、`overlaps`、`disjoint` 和 `touches`。例如，`always(one.above(two))` 會測試整段動畫。
