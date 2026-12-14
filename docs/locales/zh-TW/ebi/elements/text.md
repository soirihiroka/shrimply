# Text

```ebi-demo-open
let sample = """
First   line.
Second line with several words.
AnExtraordinarilyLongWord
""".trim()

mut mode: "normal" | "pre-wrap" | "nowrap" | "pre-line" = "normal"
mut breaking: "normal" | "anywhere" = "normal"
mut panel_width = 300pt
let heading = <Text font_size={20pt} fill="blue2" position={[0pt,-90pt]}>{mode} · {breaking}</Text>
let panel = <Box width={panel_width} height={145pt} p-16 rounded-lg bg-card_bg_dark
    white_space={mode} overflow_wrap={breaking} overflow-x-hidden
    x_align={Align.Center} y_align={Align.Center}>
    <Text font_size={18pt} text={sample} />
</Box>
panel
heading

let resize = <Animation flow="sequence">
    {animate(panel_width, to=185pt, duration=1.4s, ease="smootherstep")}
    {animate(panel_width, to=300pt, duration=1.4s, ease="smootherstep")}
</Animation>

<Animation>
    {resize.repeat(3)}
    <Animation flow="sequence">
        {wait(800ms)}
        {animate(mode, to="pre-wrap", duration=0s)}
        {wait(1.6s)}
        {animate(breaking, to="anywhere", duration=0s)}
        {wait(1.2s)}
        {animate(mode, to="nowrap", duration=0s)}
        {wait(1.3s)}
        {animate(mode, to="pre-line", duration=0s)}
        {wait(1.5s)}
        {animate(mode, to="normal", duration=0s)}
        {animate(breaking, to="normal", duration=0s)}
    </Animation>
</Animation>
```

隨著換行規則改變，面板會不斷變窄與變寬。請留意 *First* 後方的空格、*Second* 前方的斷行，以及長單字斷開的位置。

三重引號會保留斷行與空格。呼叫 `.trim()` 可移除字串兩端的空白字元。若希望將大括號視為字面文字，請使用 `r"""`。

## 選擇換行規則

`Text` 預設使用 `whitespace-normal`。你可以將工具類別套用至文字或其父層 `Box`，或繫結 `white_space={mode}` 以在動畫期間變更規則。

| 工具類別 | 空格與 Tab | 明確斷行 | 在方框邊緣自動換行 |
| --- | --- | --- | --- |
| `whitespace-normal` | 合併 | 合併 | 是 |
| `whitespace-pre-wrap` | 保留 | 保留 | 是 |
| `whitespace-pre-line` | 合併 | 保留 | 是 |
| `whitespace-nowrap` | 合併 | 合併 | 否 |
| `whitespace-pre` | 保留 | 保留 | 否 |

若要斷開會超出固定寬度的長單字，請使用 `wrap-anywhere` 或 `wrap-break-word`。若要裁切溢出內容，請使用 `overflow-x-hidden`。[Code](../code.md) 預設為 `whitespace-pre`，並在程式碼換行時保留原始碼行號。

## 選擇字體

設定 `font_size={24pt}` 與 `font={Font(["sans-serif"])}` 以選擇字體家族與大小。

若要讓文字更粗，可設定 `font_weight={650}`。字重範圍為 1 至 1000，預設為 400。可變字體可使用介於各具名樣式之間的字重。
