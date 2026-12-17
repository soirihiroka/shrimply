# Math

`Tex` typesets mathematical notation inside a [Box](../layout.md) using
[RaTeX](https://github.com/erweixin/RaTeX) with
[KaTeX syntax](https://katex.org/docs/supported).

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

## Typesetting and fonts

- Write multiline LaTeX directly as the XML body of
  `<Tex>...</Tex>`. When passing a string expression, use a raw string (`r"..."`)
  so braces stay literal and double each LaTeX backslash, as in
  `Tex(r"\\sum_{i=1}^n i")`.
- `Tex` defaults to display style (`display=true`).
  Wrap inline math in `$...$` / `\(...\)` or pass `display=false`.
- `font_size` scales the formula, `color` sets the math ink, and
  `fill`, `padding`, and alignment configure the enclosing `Box`.
- Set `font` to `"math"` (default), `"serif"`, `"sans-serif"`,
  or `"monospace"`, and `font_weight` to `400` (regular) or `700` (bold) for
  unstyled glyphs. Explicit LaTeX commands such as `\mathcal{F}` and
  `\mathbb{R}` always use their dedicated symbol faces.

## Selecting and editing fragments

- Call `equation.select(part=r"\\alpha", color=Color("blue2"))`
  to tint a complete sub-expression (such as `x^2`, `\alpha`, or
  `\frac{1}{2}`), and `equation.select()` to clear the highlight. Pass
  `occurrence=2` to target the second match in source order.
- Call `equation.edit(new_formula)` to replace the entire expression,
  or add `part=...` (and optional `occurrence=...`) to replace a single
  fragment. Unchanged fragments glide smoothly into their reflowed positions,
  delimiters resize continuously, replacement ink fades in after removed ink
  fades out, and any active selection clears automatically.

## Matching terms across edits

Pass `matches=[{from=..., to=...}]` to `equation.edit(...)` to direct how terms
correspond between the old and new formulas. A plain string selects the first
occurrence; `{part="x", occurrence=2}` selects a specific occurrence. Matched
fragments on each side must be visible, complete, and disjoint:

```ebi-scene
../scenes/tex_matching.ebi
```
