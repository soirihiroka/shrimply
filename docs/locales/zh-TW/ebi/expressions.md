# 屬性運算式

點擊檢查器屬性旁的程式碼按鈕，即可使用 [Ebi](syntax.md) 驅動該屬性。運算式會接收該屬性的一般值或關鍵影格 `value`，並在目前片段時間進行求值；最後一個運算式會產生新的數值。

```ebi
value + sin(t)
```

若要在桌面版編輯運算式時使用行內 AI 自動完成功能，請參閱 [GitHub Copilot 整合](../editor/integrations/copilot.md)。

## 撰寫運算式

當指令碼出現分支時，請使用 `return`。條件周圍的括號可省略：

```ebi
if t < 1s {
    return value
} else if t < 2s {
    return value * 2
}
value * 3
```

使用 `condition ? yes : no` 來選擇數值；只有被選中的分支會執行：

```ebi
t < 1 ? 0 : 100
```

屬性運算式支援數學運算、清單、具型別函式、區域變數以及[共用值](variables.md#sharing-values-between-clips)。建構場景、排程動畫、讀取資源與匯入則需要使用 [Ebi 場景](elements.md)。

例如，將此運算式放到 **Position** 上。在 **Signals** 中，將 **Gain** 設為所需的距離，並為 **Level source** 選擇如 `wave` 之類的數值匯出項目。使用本地預設值時，片段會向右移動 25 像素。其他運算式與場景可以將 `offset` 作為來源。

```ebi
sig level = reflect(0.25)
let gain = reflect(100)
export sig offset = level * gain
value + [offset, 0]
```

若要在不改變帶有關鍵影格的數值屬性的情況下將其共用，請在第一行寫入 `export sig amount = value`，並在最後一行寫入 `value`。

## 屬性值

* 數值會提供 `value` 與 `x`。
* 2D 與 3D 向量會將 `value` 公開為固定長度的數值清單，並提供 `x`、`y` 以及（針對 3D 的）`z`。請傳回相同長度的清單。
* 顏色會提供 `Color` 以及範圍在 `0..1` 之間的 `r`、`g`、`b` 與 `a` 通道。請傳回 Ebi 顏色，例如 `Rgb(r, g, b, alpha=0.5)` 或 `Hsv(120deg, 0.8, 1)`。
* 布林值與文字會傳回 `Bool` 與 `String`。若為離散選項，請以字串傳回其選項鍵值。

將向量直接加到帶有動畫的位置上：

```ebi
value + [0, sin(t * 4) * 20]
```

## 專案數值與時間

* `t` 為片段的運算式時間（`time` 與 `local_t` 為別名）。這些值與 `duration` 使用 Ebi 的精確 `Duration` 型別，當作為 `Number` 使用時會轉換為秒數。
* `fps` 為使用精確 `Rate` 型別的有效影格率；將持續時間乘以 `fps` 可得到影格數。
* `canvas_width` 與 `canvas_height` 提供專案畫布尺寸。`media_width` 與 `media_height`（別名為 `source_width` / `source_height`）提供來源尺寸，若無則退回使用畫布尺寸。
* `seed` 為針對目前項目與時間的確定性整數。

`frame_index(t, fps)` 會傳回所屬的影格索引。`timecode(frame, fps, drop_frame=false)` 會將非負影格格式化為 SMPTE 時間碼，而 `timecode_parts` 則會傳回 `{hours, minutes, seconds, frames}`：

```ebi
timecode(frame_index(t, fps), fps, drop_frame=true)
```

## 數學與音訊

`sin`、`cos` 與 `tan` 接受弳度或如 `45deg` 的角度。`lerp(a, b, progress)` 會對數值或相符的數值清單進行內插。`trunc` 會捨去數值的小數部分。

`random()` 會傳回範圍在 `[-1, 1)` 內的確定性取樣。`shake()` 會在目前時間產生平滑雜訊——傳入無因次相位可控制其速率，傳入不同種子則可產生彼此獨立的軸向：

```ebi
let phase = t * 8
value + [shake(phase, 0), shake(phase, 1)] * 12
```

`vol()` 會傳回完整混音在 `0..1` 之間的目前峰值振幅。`vol([0, 2])` 會選取以 0 為起始索引的音訊軌道。`mouth()` 與 `mouth([0, 2])` 遵循相同的軌道選取規則；請參閱[對嘴同步](lip-sync.md)。

## 錯誤

當運算式為空、已停用、執行失敗或傳回錯誤型別時，Shrimply 會退回使用該屬性的一般值或關鍵影格數值。
