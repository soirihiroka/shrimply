# Code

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

Die Vorschau folgt einer Vim-Bearbeitungssequenz. `v` startet eine zeichenweise Auswahl,
`l` erweitert sie, `:%s` ersetzt den Regex-Treffer, und `zc` sowie `zo` schließen und öffnen die
`summarize`-Faltung. Ändere `replacement` oder probiere `effect = "morph"` im Quelltext aus.

Gib Inline-Quelltext ein `lang` mit und übergib ihn als `code={source}` oder als literalen XML-Rumpf.
Verwende `src="file.py"`, um eine Datei relativ zum Szenen-Quelltext zu laden.
Feste Abmessungen ermöglichen es dir zu [scrollen](elements/box.md#scrolling) oder [lange Zeilen umzubrechen](elements/text.md).

Ein `Code`-Element verwendet standardmäßig eine Festbreitenschrift. `Text` verwendet standardmäßig eine serifenlose Schrift.

Beide akzeptieren eine Liste von Cursorn. Zeilen und Spalten beginnen bei 1. Ein `"bar"`-Cursor
markiert eine Einfügemarke. Ein `"block"`-Cursor deckt standardmäßig das nächste Zeichen ab.
Lege `color`, `width` oder `radius` fest, um beide Formen anzupassen.

```ebi
<Text cursors={[
    TextCursor(1, 1, shape="block", color=Color("#62a0ea66")),
    TextCursor(1, 6, width=2pt, radius=1pt),
]}>Ready</Text>
```

## Patchen und Bearbeiten

`CodeStyle`, `CodeTheme` und `CodeSpan` benennen die Datensätze, die von den gleichnamigen
Konstruktoren zurückgegeben werden. `Text.edit` und `Code.edit` dauern standardmäßig `0s`.
Ein- und Ausklappen dauern standardmäßig `100ms`. Andere zeitgesteuerte Methoden dauern standardmäßig `300ms`.
Lege `ease` fest, um den zeitlichen Verlauf einer zeitgesteuerten Bearbeitung zu ändern.
Der Standardwert ist `"spring"`.

```ebi-signature
view.edit(text?: String, font?: Font, animation: EditAnimation = "morph"): Animation
code.patch(patch?: String, src?: String, animation: EditAnimation = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: EditAnimation = "morph",
               file?: String): Animation
```

Verwende `edit(text, font=...)` auf einem `Text` oder `Code`, um dessen Inhalt
auf der Zeitleiste zu ersetzen. Verwende `edit(font=...)`, um die Schriftart zu ändern und den
aktuellen Text beizubehalten. Bei Text, der durch ein Signal gesteuert wird, binde die Schriftart an ein Signal,
um sie über die Zeit zu ändern. Ein `Code` hebt die Ersetzung in seiner aktuellen Sprache hervor.
Verwende `selection.edit(code=...)`, um einen Quelltextbereich zu ersetzen, oder übergib einen
Unified-Diff-String an `code.patch(patch=...)`. Beide Methoden akzeptieren eine Ersetzungs- oder Patch-Datei
über `src=...` anstelle von Inline-Inhalten.
Gib `file` an, wenn der Diff Änderungen für mehrere Dateien enthält.

* `type` behält das gemeinsame Präfix eines geänderten Abschnitts bei, löscht rückwärts bis zum ersten Unterschied und tippt dann die Ersetzung ein.
* `morph` verschiebt erhalten gebliebenen Text und blendet Zeichen, die hinzukommen oder wegfallen, ein bzw. aus.

`EditAnimation` ist `"type" | "morph"`. Zeitgesteuerte Methoden akzeptieren ein `Easing` wie `"linear"` oder `"smooth"`.

## Bereich auswählen

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` benötigt einen Selektor und einen eindeutigen Treffer. `ranges` gibt alle Treffer zurück,
gegebenenfalls auch eine leere Menge; `occurrence` ist nur bei `range` verfügbar.

| Selektor | Bedeutung |
| --- | --- |
| `name="WorkQueue.push"` | Qualifizierter Deklarationsname; ein eindeutiger einfacher Name funktioniert ebenfalls. |
| `level=2` | Syntaxtiefe. |
| `line=24, end_line=28` | Quelltext-Zeilenintervall. |
| `line=24, column=8, length=5` | Text innerhalb einer Quelltextzeile. |
| `character=120, length=8` | Text an einem globalen Zeichen-Offset. |
| `regex="return [0-9]+", occurrence=2` | Ein Regex-Treffer; verwende Raw-Strings für Regex-Klammern. |
| `within=code.range(name="WorkQueue")` | Schränkt einen anderen Selektor auf dieses Intervall ein. |

Zeilen, Spalten, Zeichen und Vorkommen beginnen bei 1. Der Selektor `end_line`
schließt diese Zeile ein; zurückgegebene `CodeRange`-Endpunkte sind exklusiv.
Gebundene Bereiche gehören zu einer Ansicht bzw. Revision. Frage nach einem Patch erneut ab;
Inline-Ketten werden aufgelöst, wenn ihre Animation platziert wird.

## Einklappen und Stil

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

Das erste Ein- und Ausklappen verwendet standardmäßig `"collapse"` und `"expand"`. Die sichtbare Höhe
des Rumpfs ändert sich, während sich die Zeilen darunter bewegen. Das zweite Paar verwendet `"fade"`,
um die Layouts überzublenden. Probiere `alternate = "morph"` aus, um erhalten gebliebenen Text zu verschieben
und geänderte Teile ein- bzw. auszublenden.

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

Faltungen wirken sich unabhängig auf jeweils einen Gültigkeitsbereich aus. Eine Zeilen- oder Regex-Auswahl wählt
den innersten umschließenden Gültigkeitsbereich. Dieselben Animationsoptionen funktionieren mit
`code.fold(range=selection)` und `code.unfold(range=selection)`.

`CodeStyle` akzeptiert Füllung, Hintergrund, Deckkraft, Fett, Kursiv, Unterstrichen und Durchgestrichen;
`CodeTheme` wendet benannte Capture-Regeln an, und `CodeSpan` überschreibt
explizite Quelltextbereiche. Spätere Spans haben Vorrang. `code.select()` hebt die Auswahl auf;
`code.style(spans=[])` entfernt Span-Überschreibungen.

Lege `selection` in `CodeTheme` fest, um die Hervorhebungsfarbe und den Alpha-Wert zu steuern,
und `selection_radius`, um den Eckenradius festzulegen. Verwende
`code.style(theme=..., duration=...)`, um eine der beiden Änderungen zu animieren, während ein Bereich
ausgewählt ist. Lege `inactive_opacity=1` fest, um den umgebenden Code bei voller Deckkraft zu belassen.

Zeilennummern und Gültigkeitsbereichs-Indikatoren sind standardmäßig ausgeblendet. Animiere sie mit
`code.style(line_numbers=true, scope_indicators=true)`. Bereichspfeile (Chevrons) drehen sich
beim Einklappen mit. Eine signalgesteuerte Eigenschaft muss über ihre Eingabe geändert werden,
statt über einen zweiten Stil- oder Patch-Schreiber.

Mitgelieferte Sprachen: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON,
Bash, TOML, YAML, SQL und Klartext. Ungültig dargestellter Code bleibt mit
Syntaxdiagnosen sichtbar.
