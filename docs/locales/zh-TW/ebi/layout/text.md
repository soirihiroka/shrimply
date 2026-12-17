# 文字

`Text` 負責算繪具樣式的多行排版，可參與 [Box 版面配置](../layout.md)，並支援動畫內容編輯、字型切換與可見游標。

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


## 換行與空白字元

`Text` 預設使用 `whitespace-normal`（而[程式碼](../code.md)預設使用 `whitespace-pre`）。可直接對 `Text` 套用工具類別、從外層 `Box` 繼承，或繫結 `white_space={mode}` 動態切換：

| 工具類別 | 空格與 Tab | 明確斷行 | 在方框邊緣自動換行 |
| --- | --- | --- | --- |
| `whitespace-normal` | 合併 | 合併 | 是 |
| `whitespace-pre-wrap` | 保留 | 保留 | 是 |
| `whitespace-pre-line` | 合併 | 保留 | 是 |
| `whitespace-nowrap` | 合併 | 合併 | 否 |
| `whitespace-pre` | 保留 | 保留 | 否 |

加上 `wrap-anywhere` 或 `wrap-break-word`（`overflow_wrap`）可斷開超出固定寬度的長詞，加上 `overflow-x-hidden` 則可裁切水平溢出。

## 字型與字重

- `Font(["Bricolage Grotesque", "sans-serif"])` 指定依序備援的字型堆疊，可包含已安裝字型、內建字型、遠端 Google Fonts 或相對字型檔案路徑。`Text` 預設使用 `Font(["sans-serif"])`；[程式碼](../code.md)預設使用 `Font(["monospace"])`。
- 設定 `font_size={24pt}`（或 `text-sm`、`text-base`、`text-lg`、`text-xl`、`title`）與 `font_weight={650}`（`1` 至 `1000`，預設 `400`；可變字型會平滑內插中間字重）。
- 設定 `fill="light1"`、`text-blue2` 或[線性漸層](../graphics.md#linear-gradients)。

## 文字編輯與游標

使用 `.edit(...)` 在時間軸上替換 `Text` 元素的字串或 `Font`，並附加 `TextCursor` 值以顯示一個或多個從 1 開始的 `(row, column)` 游標：

```ebi-demo-open
let line = <Text font_size={28pt} font_weight={650} fill="light1"
    x_align={Align.Center} y_align={Align.Center}>Draft cut</Text>
line
wait(450ms)
line.edit("Draft timeline", animation="type", duration=650ms)
wait(450ms)
line.edit("Final timeline", animation="morph", duration=650ms)
wait(500ms)
```

```ebi-signature
text.edit(
    text?: String,
    font?: Font,
    animation: "morph" | "type" = "morph",
    duration: Duration = 0s,
    ease: Easing = "spring"
): Animation

TextCursor(
    row: Number,
    column: Number,
    shape: "bar" | "block" = "bar",
    color?: Color,
    width?: Length,
    radius?: Length
): TextCursor
```

- `"type"` 會保留共同前綴，退格刪除至第一個差異處，再鍵入新字元。
- `"morph"` 會將保留的字元平移至新位置，同時淡入新增字元並淡出移除字元。
- 不傳 `text` 而呼叫 `line.edit(font=new_font)` 可原地切換字型（當文字本身由訊號驅動時，請繫結 `font={sig_font}`）。
- 可於 `Text` 或[程式碼](../code.md)傳入 `cursors=[TextCursor(1, 1, shape="block", color=Color("#62a0ea66"))]`（`"bar"` 標示插入點；`"block"` 覆蓋字元格）。
