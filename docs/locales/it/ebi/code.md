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


Passa codice in linea come corpo XML letterale o tramite `code={source}` con `lang="..."`, oppure carica un file relativo alla scena con `src="file.py"`. Dimensioni fisse consentono di [scorrere](layout.md#overflow-and-scrolling) o di [mandare a capo le righe lunghe](layout/text.md#wrapping-and-whitespace); consulta [Testo e font](layout/text.md#text-editing-and-cursors) per le opzioni di `TextCursor`.

Linguaggi inclusi: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON, Bash, TOML, YAML, SQL e testo semplice.

## Patch e modifica

```ebi-signature
code.edit(text?: String, font?: Font, animation: "morph" | "type" = "morph"): Animation
code.patch(patch?: String, src?: String, animation: "morph" | "type" = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: "morph" | "type" = "morph",
               file?: String): Animation
```

- Sostituisci l'intero blocco (`code.edit`), un intervallo selezionato (`selection.edit`), oppure applica un diff unificato (`code.patch`, passando `src="..."` per leggere da disco e `file="..."` per diff multi-file).
- `"type"` cancella all'indietro fino alla prima differenza e digita la sostituzione; `"morph"` sposta i token superstiti e applica una dissolvenza incrociata al testo aggiunto o rimosso.
- `edit` ha durata predefinita di `0s`; `patch` ha durata predefinita di `300ms` con `ease="spring"`.

## Selezionare un intervallo

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` richiede una corrispondenza univoca (`occurrence` disambigua); `ranges` restituisce tutte le corrispondenze. Righe, colonne, caratteri e occorrenze partono da 1 (`end_line` è incluso). Interroga nuovamente gli intervalli dopo l'applicazione di una `patch`.

| Selettore | Corrispondenze |
| --- | --- |
| `name="WorkQueue.push"` | Dichiarazione per nome qualificato o nome semplice univoco. |
| `level=2` | Profondità nell'albero sintattico. |
| `line=24, end_line=28` | Intervallo di righe inclusivo. |
| `line=24, column=8, length=5` | Porzione all'interno di una riga. |
| `character=120, length=8` | Offset globale in caratteri e lunghezza. |
| `regex=r"return [0-9]+", occurrence=2` | Corrispondenza di espressione regolare. |
| `within=code.range(name="WorkQueue")` | Limita un altro selettore a un intervallo esterno. |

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

- `fold` e `unfold` hanno una durata predefinita di `100ms` (agendo sull'ambito più interno che contiene `selection`).
- `CodeStyle` imposta `fill`, `background`, `opacity`, `bold`, `italic`, `underline` e `strike`; `CodeTheme` configura regole di cattura, colore `selection`, `selection_radius` e `inactive_opacity`; `CodeSpan` sovrascrive intervalli espliciti.
- `code.select()` rimuove le evidenziazioni; `code.style(spans=[])` rimuove le sovrascritture degli span.
