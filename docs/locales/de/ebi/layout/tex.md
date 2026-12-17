# Mathematik

`Tex` setzt mathematische Notation in einer [Box](../layout.md) mithilfe von [RaTeX](https://github.com/erweixin/RaTeX) und der [KaTeX-Syntax](https://katex.org/docs/supported).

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

## Satz und Schriftarten

- Schreibe mehrzeiliges LaTeX direkt als XML-Rumpf von `<Tex>...</Tex>`. Verwende beim Übergeben eines String-Ausdrucks einen Raw-String (`r"..."`), damit geschweifte Klammern wörtlich erhalten bleiben, und verdopple jeden LaTeX-Backslash, wie in `Tex(r"\\sum_{i=1}^n i")`.
- `Tex` verwendet standardmäßig den Display-Stil (`display=true`). Schließe Inline-Mathematik in `$...$` / `\(...\)` ein oder übergib `display=false`.
- `font_size` skaliert die Formel, `color` legt die Farbe der Formel fest und `fill`, `padding` sowie Ausrichtung konfigurieren die umschließende `Box`.
- Setze `font` auf `"math"` (Standard), `"serif"`, `"sans-serif"` oder `"monospace"` und `font_weight` auf `400` (normal) oder `700` (fett) für ungestylte Glyphen. Explizite LaTeX-Befehle wie `\mathcal{F}` und `\mathbb{R}` verwenden immer ihre eigenen Symbolschriften.

## Fragmente auswählen und bearbeiten

- Rufe `equation.select(part=r"\\alpha", color=Color("blue2"))` auf, um einen vollständigen Teilausdruck (wie `x^2`, `\alpha` oder `\frac{1}{2}`) einzufärben, und `equation.select()`, um die Hervorhebung aufzuheben. Übergib `occurrence=2`, um den zweiten Treffer in Quelltextreihenfolge anzusteuern.
- Rufe `equation.edit(new_formula)` auf, um den gesamten Ausdruck zu ersetzen, oder ergänze `part=...` (und optional `occurrence=...`), um ein einzelnes Fragment auszutauschen. Unveränderte Fragmente gleiten sanft in ihre neu angeordneten Positionen, Begrenzungszeichen passen ihre Größe kontinuierlich an, neuer Inhalt blendet nach dem Ausblenden des entfernten Inhalts ein, und jede aktive Auswahl wird automatisch aufgehoben.

## Terme über Bearbeitungen hinweg zuordnen

Übergib `matches=[{from=..., to=...}]` an `equation.edit(...)`, um festzulegen, wie Terme zwischen alter und neuer Formel einander entsprechen. Ein einfacher String wählt das erste Vorkommen aus; `{part="x", occurrence=2}` wählt ein bestimmtes Vorkommen aus. Zugeordnete Fragmente auf beiden Seiten müssen sichtbar, vollständig und überschneidungsfrei sein:

```ebi-scene
../scenes/tex_matching.ebi
```
