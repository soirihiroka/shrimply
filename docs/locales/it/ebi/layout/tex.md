# Matematica

`Tex` compone notazione matematica all'interno di un [Box](../layout.md) usando [RaTeX](https://github.com/erweixin/RaTeX) con la [sintassi KaTeX](https://katex.org/docs/supported).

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

## Composizione e font

- Scrivi LaTeX multiriga direttamente come corpo XML di `<Tex>...</Tex>`. Quando passi un'espressione stringa, usa una stringa raw (`r"..."`) affinché le parentesi graffe rimangano letterali e raddoppia ogni barra rovesciata LaTeX, come in `Tex(r"\\sum_{i=1}^n i")`.
- `Tex` usa lo stile display per impostazione predefinita (`display=true`). Racchiudi la matematica in linea tra `$...$` / `\(...\)` oppure passa `display=false`.
- `font_size` scala la formula, `color` imposta il colore del tratto matematico, mentre `fill`, `padding` e allineamento configurano il `Box` contenitore.
- Imposta `font` su `"math"` (predefinito), `"serif"`, `"sans-serif"` o `"monospace"`, e `font_weight` su `400` (normale) o `700` (grassetto) per i glifi senza stile. Comandi LaTeX espliciti come `\mathcal{F}` e `\mathbb{R}` usano sempre i rispettivi stili dedicati ai simboli.

## Selezionare e modificare frammenti

- Chiama `equation.select(part=r"\\alpha", color=Color("blue2"))` per colorare una sottoespressione completa (come `x^2`, `\alpha` o `\frac{1}{2}`), e `equation.select()` per rimuovere l'evidenziazione. Passa `occurrence=2` per selezionare la seconda occorrenza nell'ordine del sorgente.
- Chiama `equation.edit(new_formula)` per sostituire l'intera espressione, oppure aggiungi `part=...` (e facoltativamente `occurrence=...`) per sostituire un singolo frammento. I frammenti invariati scorrono fluidamente nelle nuove posizioni, i delimitatori si ridimensionano in modo continuo, il tratto sostitutivo appare in dissolvenza dopo la scomparsa del tratto rimosso e qualsiasi selezione attiva viene rimossa automaticamente.

## Abbinare termini tra modifiche

Passa `matches=[{from=..., to=...}]` a `equation.edit(...)` per indicare come i termini corrispondono tra la vecchia e la nuova formula. Una stringa semplice seleziona la prima occorrenza; `{part="x", occurrence=2}` seleziona un'occorrenza specifica. I frammenti abbinati su ciascun lato devono essere visibili, completi e disgiunti:

```ebi-scene
../scenes/tex_matching.ebi
```
