# 数式

`Tex` は [RaTeX](https://github.com/erweixin/RaTeX) と [KaTeX 構文](https://katex.org/docs/supported)を用いて、[Box](../layout.md) 内に数式を組版します。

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

## 組版とフォント

- 複数行の LaTeX は `<Tex>...</Tex>` の XML ボディとして直接記述します。文字列式を渡す場合は、波括弧をリテラルのまま扱うために raw 文字列（`r"..."`）を使い、`Tex(r"\\sum_{i=1}^n i")` のように各 LaTeX バックスラッシュを二重にします。
- `Tex` のデフォルトはディスプレイ数式（`display=true`）です。インライン数式にするには `$...$` / `\(...\)` で囲むか、`display=false` を渡します。
- `font_size` で数式の大きさを調整し、`color` で数式の文字色を設定します。`fill`、`padding`、揃えは外側の `Box` を設定します。
- スタイル未指定のグリフには、`font` に `"math"`（デフォルト）、`"serif"`、`"sans-serif"`、または `"monospace"`、`font_weight` に `400`（標準）または `700`（太字）を設定できます。`\mathcal{F}` や `\mathbb{R}` などの明示的な LaTeX コマンドは常に専用の記号書体を使用します。

## フラグメントの選択と編集

- `equation.select(part=r"\\alpha", color=Color("blue2"))` を呼び出すと完全な部分式（`x^2`、`\alpha`、`\frac{1}{2}` など）を着色でき、`equation.select()` でハイライトを解除できます。ソース順で 2 番目の一致を対象にするには `occurrence=2` を渡します。
- `equation.edit(new_formula)` を呼び出すと数式全体を置換し、`part=...`（および任意の `occurrence=...`）を追加すると単一のフラグメントのみを置換します。変更されないフラグメントは新しい配置先へ滑らかに移動し、区切り記号は連続的にリサイズされ、削除された文字がフェードアウトした後に新しい文字がフェードインし、アクティブな選択は自動的に解除されます。

## 編集間での項の対応付け

古い数式と新しい数式の間で項をどう対応させるかを指定するには、`equation.edit(...)` に `matches=[{from=..., to=...}]` を渡します。通常の文字列は最初の出現を選択し、`{part="x", occurrence=2}` は特定の出現を選択します。両側で対応付けるフラグメントは可視・完全かつ互いに重複しない必要があります。

```ebi-scene
../scenes/tex_matching.ebi
```
