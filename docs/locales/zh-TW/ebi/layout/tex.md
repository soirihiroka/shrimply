# 數學

`Tex` 使用 [RaTeX](https://github.com/erweixin/RaTeX) 搭配 [KaTeX 語法](https://katex.org/docs/supported)在 [Box](../layout.md) 內排版數學表示式。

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

## 排版與字型

- 直接將多行 LaTeX 撰寫為 `<Tex>...</Tex>` 的 XML 內容。傳遞字串運算式時，請使用原始字串（`r"..."`）以保持大括號為字面值，並將每個 LaTeX 反斜線重複兩次，例如 `Tex(r"\\sum_{i=1}^n i")`。
- `Tex` 預設採用展示樣式（`display=true`）。行內數學請以 `$...$` / `\(...\)` 包覆，或傳入 `display=false`。
- `font_size` 可縮放公式大小，`color` 設定數學筆色，`fill`、`padding` 與對齊屬性則設定外層 `Box`。
- 可為未指定樣式的字形將 `font` 設為 `"math"`（預設）、`"serif"`、`"sans-serif"` 或 `"monospace"`，將 `font_weight` 設為 `400`（標準）或 `700`（粗體）。`\mathcal{F}` 與 `\mathbb{R}` 等明確的 LaTeX 指令一律使用其專屬符號字體。

## 選取與編輯片段

- 呼叫 `equation.select(part=r"\\alpha", color=Color("blue2"))` 可為完整子運算式（如 `x^2`、`\alpha` 或 `\frac{1}{2}`）上色，呼叫 `equation.select()` 則可清除醒目提示。傳入 `occurrence=2` 可指定原始碼順序中的第二個相符項目。
- 呼叫 `equation.edit(new_formula)` 可取代整個運算式，或加上 `part=...`（以及選用的 `occurrence=...`）僅取代單一片段。未變動的片段會平滑滑動至重新排布後的位置，分隔符號會連續調整大小，取代內容會在移除內容淡出後淡入，且任何作用中的選取皆會自動清除。

## 跨編輯對應項目

向 `equation.edit(...)` 傳入 `matches=[{from=..., to=...}]`，以指定新舊公式間各項的對應關係。純字串會選取第一次出現；`{part="x", occurrence=2}` 則選取特定出現次序。兩側對應的片段必須可見、完整且互不重疊：

```ebi-scene
../scenes/tex_matching.ebi
```
