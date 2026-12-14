# Tex

`Tex` setzt mathematische Formeln in einer Box. Es verwendet [RaTeX](https://github.com/erweixin/RaTeX)
und unterstützt die [KaTeX-Syntax](https://katex.org/docs/supported).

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

Verwende für mehrzeilige Formeln einen wörtlichen Markup-Rumpf. Stelle in
Ebi-Zeichenketten ein `r` voran, um geschweifte Klammern beizubehalten, und
schreibe zwei Backslashes für jeden LaTeX-Backslash, wie in `Tex(r"\\sum_{i=1}^n i")`.
Ebi verwendet standardmäßig den Display-Stil. Einzelne Dollarzeichen oder `\(…\)`
wählen den Inline-Stil. Mit `display=false` setzt du den Inline-Stil explizit.
`font_size` legt die Schriftgröße der Formel fest, `color` bestimmt ihre Farbe
und `fill` setzt den Hintergrund der Box. Box-Optionen wie Innenabstand und
Ausrichtung gelten für die gesamte Formel.

Setze `font` auf `"math"` (Standard), `"serif"`, `"sans-serif"` oder `"monospace"`.
`font_weight` wählt die nächstgelegene mitgelieferte Schriftstärke, mit `400`
für normal und `700` für fett. Diese Einstellungen gelten für ungestylte
Mathe-Glyphen. Nicht abgedeckte Symbole verwenden ihre Standard-Matheschriftart,
und die mitgelieferte Monospace-Schriftart hat nur eine Stärke. Verwende Befehle
wie `\mathcal{F}` und `\mathbb{R}`, um einzelne Symbole zu gestalten.

Verwende `.select(part=...)`, um ein Formel-Fragment hervorzuheben, und
`.select()`, um die Hervorhebung aufzuheben. Übergib `.edit(...)` eine neue
Formel, um alles zu ersetzen, oder ergänze `part=`, um ein einzelnes Fragment
auszutauschen. `occurrence=2` zielt auf das zweite passende Fragment in
Quelltextreihenfolge. Wähle ein vollständiges Fragment aus, etwa `x^2`, `\alpha`
oder `\frac{1}{2}`. Bearbeitungen halten unveränderte Fragmente zusammen,
während sich die Gleichung neu anordnet. Begrenzungszeichen passen ihre Größe
an die Formel an, und die neue Schrift wird eingeblendet, nachdem die alte
ausgeblendet wurde. Eine Bearbeitung hebt die Auswahl auf.
