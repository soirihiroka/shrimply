# Codice

```ebi-demo-open
type PreviewEdit = "type" | "morph"
let effect: PreviewEdit = "type"
let pattern = r"0[0-9]"
let replacement = "04"
mut row = 1
mut column = 1
mut cursor_shape: "block" | "bar" = "block"
sig cursors: List<TextCursor> = [TextCursor(row, column, shape=cursor_shape)]
fn highlight(radius: Length): CodeTheme {
    return CodeTheme(selection=Color("#3584e470"), inactive_opacity=0.65, selection_radius=radius)
}

let view = <Code lang="python" width={84%} h-134 font_size={13pt} line_height={18pt}
    theme={highlight(0pt)} cursors={cursors} line_numbers={true} scope_indicators={true}
    position={[0pt, -14pt]} x_align={Align.Center} y_align={Align.Center}>
    def summarize(items):
        total = sum(items)
        return f"{total:02}"

    def report(items):
        label = summarize(items)
        return f"Total: {label}"
</Code>
let command_hint = <Text font={Font(["monospace"])} font_size={14pt} fill="blue2"
    position={[0pt, 81pt]} x_align={Align.Center} y_align={Align.Center}>NORMAL</Text>
view
command_hint
wait(450ms)
command_hint.edit("3Gf0v")
row = 3
column = 21
view.range(regex="0", within=view.range(name="summarize")).select(duration=250ms, ease="smooth")
wait(350ms)
command_hint.edit("l")
column = 22
view.range(regex=pattern).select(duration=250ms, ease="smooth")
view.style(theme=highlight(2pt), duration=500ms, ease="smooth")
wait(400ms)
command_hint.edit("<Esc>")
view.select(duration=200ms)
command_hint.edit(":%s/" + pattern + "/" + replacement + "/")
view.range(regex=pattern).select(duration=250ms, ease="smooth")
wait(650ms)
cursor_shape = "bar"
view.range(regex=pattern).edit(code=replacement, duration=750ms, animation=effect)
wait(400ms)
cursor_shape = "block"
command_hint.edit("ggzc")
row = 1
column = 1
view.range(name="summarize").fold(duration=150ms, ease="smooth")
wait(650ms)
command_hint.edit("zo")
view.range(name="summarize").unfold(duration=150ms, ease="smooth")
wait(900ms)
```

L'anteprima segue una sequenza di modifica in Vim. `v` avvia una selezione per
caratteri, `l` la estende, `:%s` sostituisce la corrispondenza dell'espressione
regolare, mentre `zc` e `zo` chiudono e aprono il blocco comprimibile `summarize`.
Modifica `replacement` o prova `effect = "morph"` nel sorgente.

Assegna un attributo `lang` al codice sorgente in linea e passalo come
`code={source}` oppure come corpo XML letterale. Usa `src="file.py"` per
caricare un file relativo al sorgente della scena. Dimensioni fisse consentono di
[scorrere](elements/box.md#scrolling) o di
[mandare a capo le righe lunghe](elements/text.md).

Un elemento `Code` usa per impostazione predefinita un font a spaziatura fissa.
`Text` usa un font sans-serif.

Entrambi accettano un elenco di cursori. Righe e colonne partono da 1. Un cursore
`"bar"` indica un punto di inserimento. Un cursore `"block"` copre per
impostazione predefinita il carattere successivo. Imposta `color`, `width` o
`radius` per personalizzare ciascuna forma.

```ebi
<Text cursors={[
    TextCursor(1, 1, shape="block", color=Color("#62a0ea66")),
    TextCursor(1, 6, width=2pt, radius=1pt),
]}>Ready</Text>
```

## Patch e modifica

`CodeStyle`, `CodeTheme` e `CodeSpan` indicano i record restituiti dai rispettivi
costruttori omonimi. `Text.edit` e `Code.edit` hanno come durata predefinita
`0s`. Compressione ed espansione hanno come valore predefinito `100ms`. Gli
altri metodi temporizzati hanno come valore predefinito `300ms`. Imposta `ease`
per cambiare il ritmo di una modifica temporizzata; il valore predefinito è
`"spring"`.

```ebi-signature
view.edit(text?: String, font?: Font, animation: EditAnimation = "morph"): Animation
code.patch(patch?: String, src?: String, animation: EditAnimation = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: EditAnimation = "morph",
               file?: String): Animation
```

Usa `edit(text, font=...)` su un elemento `Text` o `Code` per sostituirne il
contenuto sulla sequenza. Usa `edit(font=...)` per cambiare il font mantenendo il
testo attuale. Per il testo guidato da un segnale, associa il font a un segnale
per cambiarlo nel tempo. Un elemento `Code` evidenzia la sostituzione nel suo
linguaggio corrente. Usa `selection.edit(code=...)` per sostituire un
intervallo del sorgente, oppure passa una stringa diff unificata a
`code.patch(patch=...)`. Entrambi i metodi accettano un file di sostituzione o
di patch tramite `src=...` al posto del contenuto in linea. Specifica `file`
quando il diff contiene modifiche per più file.

* `type` mantiene il prefisso condiviso della sequenza modificata, cancella indietro fino alla prima differenza e poi digita la sostituzione.
* `morph` sposta il testo invariato e applica una dissolvenza ai caratteri che entrano o escono.

`EditAnimation` corrisponde a `"type" | "morph"`. I metodi temporizzati accettano un valore `Easing` come `"linear"` o `"smooth"`.

## Selezionare un intervallo

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` richiede un selettore e una corrispondenza univoca. `ranges` restituisce
tutte le corrispondenze, eventualmente vuote; `occurrence` è disponibile solo su
`range`.

| Selettore | Significato |
| --- | --- |
| `name="WorkQueue.push"` | Nome di dichiarazione qualificato; funziona anche un nome semplice univoco. |
| `level=2` | Profondità sintattica. |
| `line=24, end_line=28` | Intervallo di righe del sorgente. |
| `line=24, column=8, length=5` | Testo all'interno di una riga del sorgente. |
| `character=120, length=8` | Testo a un offset globale in caratteri. |
| `regex="return [0-9]+", occurrence=2` | Corrispondenza di un'espressione regolare; usa stringhe raw per le parentesi graffe della regex. |
| `within=code.range(name="WorkQueue")` | Limita un altro selettore a questo intervallo. |

Righe, colonne, caratteri e occorrenze partono da 1. Il selettore `end_line`
include tale riga; gli estremi di `CodeRange` restituiti sono esclusivi. Gli
intervalli associati appartengono a una singola vista/revisione. Esegui
nuovamente la query dopo una patch; le catene in linea vengono risolte quando la
relativa animazione viene posizionata.

## Compressione e stile

```ebi-demo-open
let alternate: "fade" | "morph" = "fade"
let view = <Code lang="python" width={86%} h-114 font_size={12pt}
    line_numbers={true} scope_indicators={true}
    x_align={Align.Center} y_align={Align.Center}>
    def total(x, y):
        result = x + y
        return result

    print(total(2, 3))
</Code>
let scope = view.range(name="total")
view
wait(500ms)
scope.fold(duration=300ms, ease="linear")
wait(400ms)
scope.unfold(duration=300ms, ease="linear")
wait(500ms)
scope.fold(animation=alternate, duration=300ms, ease="linear")
wait(400ms)
scope.unfold(animation=alternate, duration=300ms, ease="linear")
wait(500ms)
```

La prima compressione ed espansione utilizzano per impostazione predefinita
`"collapse"` e `"expand"`. L'altezza visibile del corpo cambia man mano che le
righe sottostanti si spostano. La seconda coppia utilizza `"fade"` per applicare
una dissolvenza incrociata tra i layout. Prova `alternate = "morph"` per
spostare il testo invariato e applicare la dissolvenza alle parti modificate.

```ebi-signature
selection.fold(animation: "collapse" | "morph" | "fade" = "collapse"): Animation
selection.unfold(animation: "expand" | "morph" | "fade" = "expand"): Animation
selection.select(): Animation
selection.scroll_to(align: "nearest" | "start" | "center" | "end" = "nearest"): Animation
selection.style(style: CodeStyle): Animation
code.select(ranges?: List<CodeRange>): Animation
code.style(spans?: List<CodeSpan>, theme?: CodeTheme,
           line_numbers?: Bool, scope_indicators?: Bool): Animation
```

Le compressioni interessano un singolo ambito in modo indipendente. Una selezione
di riga o tramite regex sceglie l'ambito più interno che la contiene. Le stesse
opzioni di animazione funzionano con `code.fold(range=selection)` e
`code.unfold(range=selection)`.

`CodeStyle` accetta riempimento, sfondo, opacità, grassetto, corsivo,
sottolineato e barrato; `CodeTheme` applica regole di cattura con nome, mentre
`CodeSpan` sovrascrive intervalli espliciti del sorgente. Gli span successivi
prevalgono. `code.select()` cancella la selezione; `code.style(spans=[])`
rimuove le sovrascritture degli span.

Imposta `selection` su `CodeTheme` per controllare il colore e il canale alfa
dell'evidenziazione, e `selection_radius` per controllarne il raggio degli
angoli. Usa `code.style(theme=..., duration=...)` per animare una di queste
modifiche mentre un intervallo è selezionato. Imposta `inactive_opacity=1` per
mantenere il codice circostante a opacità piena.

I numeri di riga e gli indicatori di ambito sono nascosti per impostazione
predefinita. Animali con `code.style(line_numbers=true, scope_indicators=true)`.
Le icone chevron degli ambiti ruotano con la compressione. Una proprietà gestita
da un segnale deve essere modificata tramite il relativo input, anziché
attraverso un secondo writer di stile o patch.

Linguaggi inclusi: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON,
Bash, TOML, YAML, SQL e testo semplice. Il codice visualizzato non valido rimane
visibile con la diagnostica di sintassi.
