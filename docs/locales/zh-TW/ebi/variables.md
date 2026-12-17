# 變數

```ebi-demo-open
mut level = 0.25
let track_width = 252pt
sig bar_width = track_width * level
sig diameter = 32pt + 88pt * level
sig angle = 180deg * level

<Box flex-col items-center gap-12 x_align={Align.Center} y_align={Align.Center}>
    <Box width={track_width} h-120>
        <Box absolute width={diameter} height={diameter} rounded-full bg-green3
            position={[-25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
        <Box absolute w-84 h-54 rounded-6 bg-orange2 rotation={angle}
            position={[25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
    </Box>
    <Text font_size={36pt} font_weight={650} fill="light1">{level:.0%}</Text>
    <Box width={track_width} h-8 rounded-full bg-dark3>
        <Box absolute width={bar_width} h-full rounded-full bg-blue3
            x_align={Align.Start} y_align={Align.Center} />
    </Box>
</Box>

animate(level, to=0.9, duration=1.4s, ease="smootherstep")
animate(level, to=0.25, duration=1.4s, ease="smootherstep")
```


## 繫結與反應式更新

Ebi 提供三種繫結形式：

- `let` 會擷取當下數值的不可變快照。
- `mut` 會建立可變輸入，你可以重新指派或使用 `animate(...)` 來驅動它。
- `sig` 會定義衍生自其他輸入的反應式訊號，每當這些輸入變更時就會自動更新。

標準名稱受到保護，若遮蔽外層繫結將會產生錯誤。

元素屬性會保留即時運算式。當你需要快照而非即時相依性時，請使用 `let saved = level`。訊號運算式必須是純函式，且兩個動畫不能同時寫入同一個 `mut` 輸入。

關於在函式中傳遞與回傳即時訊號，請參閱[訊號參數與回傳值](functions.md#signal-parameters-and-returns)。關於關鍵影格訊號動畫，請參閱[曲線](types/curves.md)。

## 反射輸入

`reflect(default, key=..., label=...)` 會在模組作用域公開具型別的執行期輸入，讓使用者可以在 Shrimply 的檢查器、瀏覽器遊樂場或 [CLI](cli.md#reflected-input-overrides) 中調整數值：

```ebi-demo
let title = reflect("Opening titles")
let accent = reflect(Color("blue3"), key="palette.accent", label="Accent Color")
let max_lines: Option<Number> = reflect(None)
let opacity: Percent<0%, 100%, 5%> = reflect(50%)
let style = { fill=reflect(Color("light1")), radius=reflect(12pt) }
{title=title, colors=[accent, style.fill], max_lines=max_lines, opacity=opacity, style=style}
```


### 有界數值與單位型別

`Percent<0%, 100%, 5%>` 依序宣告包含端點的最小值、包含端點的最大值以及檢查器控制項的步進值。三個引數皆使用基礎型別的單位——例如播放速度使用 `Number<0.25, 3, 0.05>`，延遲時間使用 `Duration<0s, 2s, 50ms>`。在邊界範圍內的明確數值（例如 `53%`）仍然有效，且 Ebi 會對預設值與覆寫值進行邊界檢查。

你可以指定任一引數名稱來單獨設定。例如，`Length<step=1pt>` 會保留長度的無邊界設定，並將其檢查器控制項的增量設為 1 pt；`Length<12pt, step=1pt>` 則同時設定最小值。省略的邊界與增量會沿用基礎型別的設定。

### 反射規則

- 預設鍵值為 `relative/file.ebi::variable_name`（加上巢狀欄位路徑，例如 `style.fill`）。請設定明確的 `key="..."` 以便在變數重新命名時仍能維持已儲存覆寫值的穩定性；重複的鍵值將會失敗。
- `reflect` 必須在模組範圍內執行一次，不可位於輔助函式、迴圈或分支之中。在 `sig` 宣告中，它必須是整個初始化運算式；請將計算放在獨立的訊號中。

### 在剪輯之間共用值

在 Shrimply 中，`let gain = reflect(100)` 會為片段提供一個可編輯的常數。若輸入也需要接受外部連線，請使用 `sig level = reflect(0.25)`。在您覆寫它或連線至來源之前，預設值會提供本地值。

在最上層的 `let` 或 `sig` 前加上 `export`，即可將其值提供給其他片段。例如，以下場景會匯出一個持續變化的數值與一個可編輯的顏色。

```ebi
export let accent = reflect(Color("red"))
mut progress = 0
export sig wave = progress * 0.5
<Box w-100 h-100 fill={accent} opacity={wave}/>
animate(progress, to=1, duration=2s)
```

在接收片段的 **Signals** 檢視器中，從輸入的 **source** 選單選擇相容的匯出項目。此選單會列出同一序列中的場景與[屬性運算式](expressions.md)，並排除會造成循環的連線。Shrimply 會使用來源片段自身的時鐘，在目前的序列時間點對來源進行取樣。選擇 **Local** 可中斷連線並還原您的本地值。遺失的匯出項目會顯示為 **Unavailable**，直到您中斷連線或選擇替代來源為止。
