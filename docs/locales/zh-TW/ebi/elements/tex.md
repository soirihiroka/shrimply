# Tex

`Tex` 會在 Box 中排版數學公式。它使用 [RaTeX](https://github.com/erweixin/RaTeX) 並支援 [KaTeX 語法](https://katex.org/docs/supported)。

```ebi-demo-open
let equation = <Tex font_size={24pt} x_align={Align.Center} y_align={Align.Center}>
    \mathbf{A} = \begin{pmatrix} x^2 & \alpha \\ \beta & \frac{1}{2} \end{pmatrix}
</Tex>
equation.write(duration=750ms)
equation.select(part=r"\\alpha", color=Color("blue2"), duration=350ms)
wait(350ms)
equation.edit(r"\\sqrt{y_1}", part=r"\\alpha", duration=900ms)
wait(650ms)
```

多行數學公式請使用字面標記主體。在 Ebi 字串中，在字串前加上 `r` 可保留大括號，並為每個 LaTeX 反斜線寫兩個反斜線，例如 `Tex(r"\\sum_{i=1}^n i")`。Ebi 預設使用展示樣式（display style）。單個錢字號或 `\(…\)` 會選用行內樣式（inline style）。若要明確設定行內樣式，請使用 `display=false`。`font_size` 設定數學公式的大小，`color` 設定公式的筆色，`fill` 設定 Box 背景。內距與對齊等 Box 選項會套用至整個公式。

將 `font` 設為 `"math"`（預設值）、`"serif"`、`"sans-serif"` 或 `"monospace"`。`font_weight` 會選擇最接近的內建字重，其中 `400` 代表標準、`700` 代表粗體。這些設定適用於未套用樣式的數學字形。未涵蓋的符號會使用其標準數學字體，且內建的等寬字體僅有一種字重。若要為個別符號設定樣式，請使用如 `\mathcal{F}` 和 `\mathbb{R}` 等指令。

使用 `.select(part=...)` 來醒目提示數學片段，使用 `.select()` 則可清除醒目提示。傳入新公式給 `.edit(...)` 可取代整段公式，或加上 `part=` 以取代單一片段。`occurrence=2` 會依原始碼順序指定第二個符合的片段。請選取完整的片段，例如 `x^2`、`\alpha` 或 `\frac{1}{2}`。編輯時，未變更的片段會在方程式重新排版時保持在一起。定界符會隨公式大小自動調整，而替換後的筆跡會在舊筆跡淡出後淡入。執行編輯後會清除選取狀態。
