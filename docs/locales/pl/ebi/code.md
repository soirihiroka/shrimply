# Kod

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


Przekaż kod wbudowany jako dosłowną zawartość XML lub `code={source}` z atrybutem `lang="..."`, albo wczytaj plik względem sceny za pomocą `src="file.py"`. Stałe wymiary pozwalają [przewijać](layout.md#overflow-and-scrolling) lub [zawijać długie wiersze](layout/text.md#wrapping-and-whitespace); zobacz [Tekst i czcionki](layout/text.md#text-editing-and-cursors), aby poznać opcje `TextCursor`.

Wbudowane języki: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON, Bash, TOML, YAML, SQL oraz zwykły tekst.

## Łatanie i edycja

```ebi-signature
code.edit(text?: String, font?: Font, animation: "morph" | "type" = "morph"): Animation
code.patch(patch?: String, src?: String, animation: "morph" | "type" = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: "morph" | "type" = "morph",
               file?: String): Animation
```

- Zastąp cały blok (`code.edit`), zaznaczony zakres (`selection.edit`) albo zastosuj ujednolicony diff (`code.patch`, przekazując `src="..."` do odczytu z dysku oraz `file="..."` dla diffów wieloplikowych).
- `"type"` usuwa wstecz do pierwszej różnicy i wpisuje zamiennik; `"morph"` przenosi zachowane tokeny i płynnie przenika dodany lub usunięty tekst.
- `edit` domyślnie trwa `0s`; `patch` domyślnie trwa `300ms` z `ease="spring"`.

## Zaznaczanie zakresu

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` wymaga jednoznacznego dopasowania (`occurrence` usuwa niejednoznaczność); `ranges` zwraca wszystkie dopasowania. Wiersze, kolumny, znaki i wystąpienia są liczone od 1 (`end_line` jest włączny). Ponownie odpytaj zakresy po zastosowaniu `patch`.

| Selektor | Dopasowania |
| --- | --- |
| `name="WorkQueue.push"` | Deklaracja według nazwy kwalifikowanej lub unikalnej nazwy prostej. |
| `level=2` | Głębokość w drzewie składniowym. |
| `line=24, end_line=28` | Włączny przedział wierszy. |
| `line=24, column=8, length=5` | Fragment wewnątrz wiersza. |
| `character=120, length=8` | Globalne przesunięcie znakowe i długość. |
| `regex=r"return [0-9]+", occurrence=2` | Dopasowanie wyrażenia regularnego. |
| `within=code.range(name="WorkQueue")` | Ogranicza inny selektor do zewnętrznego zakresu. |

## Zwijanie i stylowanie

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

- `fold` i `unfold` domyślnie trwają `100ms` (działając na najbardziej wewnętrznym zakresie zawierającym `selection`).
- `CodeStyle` ustawia `fill`, `background`, `opacity`, `bold`, `italic`, `underline` i `strike`; `CodeTheme` konfiguruje reguły przechwytywania, kolor `selection`, `selection_radius` oraz `inactive_opacity`; `CodeSpan` nadpisuje jawne zakresy.
- `code.select()` czyści podświetlenia; `code.style(spans=[])` usuwa nadpisania fragmentów.
