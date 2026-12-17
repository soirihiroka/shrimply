# 動畫

Ebi 在時間上配置動畫的方式，就像 [Box](layout.md) 在空間中配置元素一樣。`Animation` 會排程其子項目。它的 `gap`、`padding` 和 `margin` 接受如 `250ms` 的時間長度，而形狀的位置仍使用點數或百分比。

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


## 流程與間距

| 控制項 | 對時間軸的影響 |
| --- | --- |
| `flow="parallel"` | 預設情況下子項目會同時執行，各自擁有自己的時間長度。自動計算尺寸的群組會採用最長的流程內（in-flow）跨度加上其自身內距。 |
| `flow="sequence"` | 子項目依序播放。頂層的動畫陳述式也會依序播放。 |
| `gap` | 在序列中相鄰的子項目之間插入時間。 |
| `stagger={150ms}` | 在平行流中，為每個後續子項目的開始延遲增加 150ms。絕對定位的子項目保有自身時序，不計入此延遲。 |
| `padding`、`padding_start`、`padding_end` | 在群組的開頭和結尾保留時間。`padding` 會同時設定兩側，而特定側的屬性可將其覆寫。 |
| `margin`、`margin_start`、`margin_end` | 在父項目的流程中為子項目周圍保留時間。`margin` 會同時設定兩側。 |
| `wait(500ms)` | 作為子項目或頂層陳述式新增明確的暫停。 |
| `wait_until("reveal", at=2s)` | 維持目前場景，直到距離 Ebi 原始檔開始滿兩秒。 |


### 與旁白同步

在入口指令碼中直接使用 `wait_until`，每個唯一的字面值名稱僅使用一次。提示點（cue）必須位於前一段動畫結束時或之後。下一個動作會於提示點開始，因此修改較早的停頓時，後續提示點仍維持在指定時間。

```ebi-scene
scenes/cues.ebi
```

在 Shrimply 中，沿著 Ebi 片段底部拖曳名稱即可更改該片段中提示點的時間。標記會貼齊專案影格並保持在可用停頓範圍內。放開即可儲存為單次編輯，或復原以恢復原時間。片段邊緣處會優先回應修剪控制點。標籤會顯示於頂層的原始播放歷程中。您也可以在檢視器中編輯時間，包括標籤彼此過近而無法顯示時。CLI 接受如 `--set cue.reveal='"3/2s"'` 的時間長度覆寫。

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
| `transform_to(to)` | 在保留接收者身分的同時，將形狀變形為目標形狀。 |
| `transform_from_copy(from)` | 從來源的複本動畫過渡至接收者，同時讓來源留在原地。 |
| `fill_to(color)` | 變更填色。 |
| `fade_in()`、`fade_out()` | 為不透明度製作動畫。 |
| `create()`、`uncreate()` | 繪製或擦除向量外框。 |
| `write()`、`unwrite()` | 描繪並填滿，或擦除外框。 |
| `grow_from_center()`、`shrink_to_center()` | 縮放固定尺寸、置中且未旋轉的元素。 |
| `expand_x(origin=50%)`、`stretch_x_to(number, origin=50%)` | 從原點水平展開顯示或縮放。 |
| `ripple(origin=[0.5, 0.5], tint=..., grain=1)` | 在 `Box` 上播放瞬態按壓波紋（`[0, 0]` 為左上角至 `[1, 1]` 為右下角；預設時間長度 `825ms`）。 |

使用 `animate(input, to=value, duration=1s)` 來變更[可變變數](variables.md)。傳入 `curve=` 即可透過[關鍵影格](types/curves.md)製作動畫。

### XML 動畫標籤

每個元素動畫方法也都有對應的大寫開頭標籤（例如 `<MoveTo>`、`<Shift>`、`<RotateTo>`、`<ScaleTo>`、`<FadeIn>`、`<FadeOut>`、`<FillTo>`、`<Create>`、`<Write>`、`<TransformTo>` 與 `<Ripple>`），會從外層 `<Animation target={...}>` 群組繼承 `target={element}`（如上方 `duration="match_parent"` 範例所示）。

### 變形形狀

```ebi-scene
scenes/transform.ebi
```


傳入長度相同的清單即可同時變形多個形狀。配對依照清單順序進行。設定 `match_shapes=true` 時，會忽略位置、旋轉、縮放與顏色，優先配對局部幾何相同的形狀，其餘形狀再依序配對。

請使用靜態 `Path` 元素，或具有固定長度與純色填滿的空 `Box` 元素。將開放筆畫與開放筆畫配對、封閉筆畫與封閉筆畫配對、填滿形狀與填滿形狀配對。每一對皆須使用相同的父座標、對齊方式、筆畫樣式、邊框、效果、延展與顯示設定。對於置中路徑，請將兩個 Box 對齊都設為 `Align.Center`。請將內距、裁切與材質留在外層容器 Box 上。變形會同時控制形狀、位置、旋轉、縮放、填滿與不透明度。

## 視覺檢查

使用 `assert(inside_canvas(card), at=1s)` 來捕捉超出畫面的元素。其他關係還包含 `above`、`below`、`left_of`、`right_of`、`contains`、`overlaps`、`disjoint` 和 `touches`。例如，`always(one.above(two))` 會測試整段動畫。
