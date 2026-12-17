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


Übergib Inline-Code als wörtlichen XML-Rumpf oder über `code={source}` mit `lang="..."`, oder lade eine Datei relativ zur Szene mit `src="file.py"`. Feste Abmessungen ermöglichen das [Scrollen](layout.md#overflow-and-scrolling) oder das [Umbrechen langer Zeilen](layout/text.md#wrapping-and-whitespace); siehe [Text und Schriftarten](layout/text.md#text-editing-and-cursors) für `TextCursor`-Optionen.

Mitgelieferte Sprachen: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON, Bash, TOML, YAML, SQL und Klartext.

## Patchen und Bearbeiten

```ebi-signature
code.edit(text?: String, font?: Font, animation: "morph" | "type" = "morph"): Animation
code.patch(patch?: String, src?: String, animation: "morph" | "type" = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: "morph" | "type" = "morph",
               file?: String): Animation
```

- Ersetze den gesamten Block (`code.edit`), einen ausgewählten Bereich (`selection.edit`) oder wende einen Unified Diff an (`code.patch`, mit `src="..."` zum Lesen von der Festplatte und `file="..."` für Diffs mit mehreren Dateien).
- `"type"` löscht rückwärts bis zum ersten Unterschied und tippt den Ersatz ein; `"morph"` verschiebt bestehende Tokens und blendet hinzugefügten oder entfernten Text über.
- `edit` dauert standardmäßig `0s`; `patch` dauert standardmäßig `300ms` mit `ease="spring"`.

## Bereich auswählen

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` erfordert einen eindeutigen Treffer (`occurrence` löst Mehrdeutigkeiten auf); `ranges` gibt alle Treffer zurück. Zeilen, Spalten, Zeichen und Vorkommen sind 1-basiert (`end_line` ist inklusive). Frage Bereiche nach dem Anwenden eines `patch` erneut ab.

| Selektor | Treffer |
| --- | --- |
| `name="WorkQueue.push"` | Deklaration nach qualifiziertem oder eindeutigem einfachem Namen. |
| `level=2` | Tiefe im Syntaxbaum. |
| `line=24, end_line=28` | Inklusives Zeilenintervall. |
| `line=24, column=8, length=5` | Abschnitt innerhalb einer Zeile. |
| `character=120, length=8` | Globaler Zeichenversatz und Länge. |
| `regex=r"return [0-9]+", occurrence=2` | Regulärer Ausdruckstreffer. |
| `within=code.range(name="WorkQueue")` | Schränkt einen anderen Selektor auf einen äußeren Bereich ein. |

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

- `fold` und `unfold` dauern standardmäßig `100ms` (und zielen auf den innersten Gültigkeitsbereich, der `selection` enthält).
- `CodeStyle` setzt `fill`, `background`, `opacity`, `bold`, `italic`, `underline` und `strike`; `CodeTheme` konfiguriert Capture-Regeln, `selection`-Farbe, `selection_radius` und `inactive_opacity`; `CodeSpan` überschreibt explizite Bereiche.
- `code.select()` hebt Hervorhebungen auf; `code.style(spans=[])` löscht Span-Überschreibungen.
