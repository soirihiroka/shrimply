# Tex

`Tex` compone formule matematiche in un Box. Usa [RaTeX](https://github.com/erweixin/RaTeX)
e supporta [la sintassi KaTeX](https://katex.org/docs/supported).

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

Usa un corpo di markup letterale per le formule su più righe. Nelle stringhe Ebi, anteponi
`r` alla stringa per preservare le parentesi graffe e scrivi due barre rovesciate per ogni barra rovesciata LaTeX,
come in `Tex(r"\\sum_{i=1}^n i")`. Per impostazione predefinita, Ebi usa lo stile display.
I singoli segni di dollaro o `\(…\)` selezionano lo stile in linea. Usa `display=false` per impostare
esplicitamente lo stile in linea. `font_size` imposta la dimensione della formula, `color` imposta il tratto
della formula e `fill` imposta lo sfondo del Box. Le opzioni del Box come spaziatura interna e allineamento
si applicano all'intera formula.

Imposta `font` su `"math"` (valore predefinito), `"serif"`, `"sans-serif"` o `"monospace"`.
`font_weight` seleziona lo spessore incluso più vicino, con `400` per il normale e
`700` per il grassetto. Queste impostazioni si applicano ai glifi matematici privi di stile. I simboli non coperti
usano il proprio stile matematico standard e il font monospace incluso ha un solo spessore.
Usa comandi come `\mathcal{F}` e `\mathbb{R}` per applicare uno stile ai singoli simboli.

Usa `.select(part=...)` per evidenziare un frammento matematico e `.select()` per rimuovere
l'evidenziazione. Passa una nuova formula a `.edit(...)` per sostituirla interamente, oppure aggiungi
`part=` per sostituire un solo frammento. `occurrence=2` seleziona la seconda occorrenza corrispondente
nell'ordine del sorgente. Seleziona un frammento completo, come `x^2`, `\alpha`
o `\frac{1}{2}`. Le modifiche mantengono uniti i frammenti invariati mentre l'equazione
si ridispone. I delimitatori si ridimensionano insieme alla formula e il nuovo tratto appare in dissolvenza dopo
la scomparsa del vecchio tratto. Una modifica rimuove la selezione.
