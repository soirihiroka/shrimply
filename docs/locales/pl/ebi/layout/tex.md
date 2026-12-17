# Matematyka

`Tex` składa zapis matematyczny wewnątrz elementu [Box](../layout.md) przy użyciu [RaTeX](https://github.com/erweixin/RaTeX) i [składni KaTeX](https://katex.org/docs/supported).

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

## Skład i czcionki

- Wpisuj wielowierszowy LaTeX bezpośrednio jako zawartość XML znacznika `<Tex>...</Tex>`. Przekazując wyrażenie napisowe, użyj surowego napisu (`r"..."`), aby nawiasy klamrowe pozostały dosłowne, i podwój każdy ukośnik odwrotny LaTeX, jak w `Tex(r"\\sum_{i=1}^n i")`.
- `Tex` domyślnie używa stylu blokowego (`display=true`). Otocz matematykę śródliniową znakami `$...$` / `\(...\)` albo przekaż `display=false`.
- `font_size` skaluje wzór, `color` ustawia kolor znaków matematycznych, a `fill`, `padding` i wyrównanie konfigurują otaczający `Box`.
- Ustaw `font` na `"math"` (domyślnie), `"serif"`, `"sans-serif"` lub `"monospace"`, a `font_weight` na `400` (zwykła) lub `700` (pogrubiona) dla nieostylowanych glifów. Jawne polecenia LaTeX, takie jak `\mathcal{F}` i `\mathbb{R}`, zawsze korzystają z dedykowanych krojów symboli.

## Zaznaczanie i edycja fragmentów

- Wywołaj `equation.select(part=r"\\alpha", color=Color("blue2"))`, aby zabarwić pełne podwyrażenie (takie jak `x^2`, `\alpha` lub `\frac{1}{2}`), oraz `equation.select()`, aby usunąć podświetlenie. Przekaż `occurrence=2`, aby wskazać drugie wystąpienie w kolejności źródłowej.
- Wywołaj `equation.edit(new_formula)`, aby zastąpić całe wyrażenie, albo dodaj `part=...` (i opcjonalnie `occurrence=...`), aby wymienić pojedynczy fragment. Niezmienione fragmenty płynnie przesuwają się na nowe miejsca, ograniczniki zmieniają rozmiar w sposób ciągły, nowy zapis pojawia się po zaniknięciu usuniętego, a aktywne zaznaczenie zostaje automatycznie wyczyszczone.

## Dopasowywanie wyrazów między edycjami

Przekaż `matches=[{from=..., to=...}]` do `equation.edit(...)`, aby wskazać, jak wyrazy starego i nowego wzoru odpowiadają sobie nawzajem. Zwykły napis wybiera pierwsze wystąpienie; `{part="x", occurrence=2}` wybiera konkretne wystąpienie. Dopasowane fragmenty po każdej stronie muszą być widoczne, kompletne i rozłączne:

```ebi-scene
../scenes/tex_matching.ebi
```
