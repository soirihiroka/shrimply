# Tex

`Tex` は Box 内に数式を組版します。[RaTeX](https://github.com/erweixin/RaTeX) を使用し、[KaTeX 構文](https://katex.org/docs/supported) に対応しています。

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

複数行の数式にはリテラルマークアップ本体を使用します。Ebi の文字列では、波括弧をそのまま保持するために文字列の前に `r` を付け、`Tex(r"\\sum_{i=1}^n i")` のように LaTeX のバックスラッシュ 1 つにつきバックスラッシュを 2 つ記述します。Ebi ではデフォルトでディスプレイ数式スタイルが使用されます。単一のドル記号または `\(…\)` を使用するとインラインスタイルが選択されます。明示的にインラインスタイルを設定するには `display=false` を指定します。`font_size` は数式のサイズ、`color` は数式の文字色、`fill` は Box の背景色を設定します。パディングや配置などの Box オプションは数式全体に適用されます。

`font` には `"math"`（デフォルト）、`"serif"`、`"sans-serif"`、または `"monospace"` を設定します。`font_weight` はバンドルされているフォントの中で最も近いウェイトを選択し、`400` が標準、`700` が太字になります。これらの設定はスタイルが指定されていない数式グリフに適用されます。対象外の記号には標準の数式書体が使用され、バンドルされている等幅フォントには 1 種類のウェイトのみが含まれます。個々の記号にスタイルを適用するには `\mathcal{F}` や `\mathbb{R}` などのコマンドを使用します。

数式の一部をハイライトするには `.select(part=...)` を使用し、ハイライトを解除するには `.select()` を使用します。数式全体を置き換えるには `.edit(...)` に新しい数式を渡し、一部のフラグメントだけを置き換えるには `part=` を追加します。`occurrence=2` は、ソース順で 2 番目に一致するフラグメントを対象にします。`x^2`、`\alpha`、`\frac{1}{2}` のように、独立した完全なフラグメントを選択してください。編集時は、数式がリフローしても変更されないフラグメントはまとまったまま維持されます。区切り記号は数式に合わせてサイズが調整され、古い文字がフェードアウトした後に新しい文字がフェードインします。編集を実行すると選択状態は解除されます。
