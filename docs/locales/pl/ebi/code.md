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

Podgląd prezentuje sekwencję edycji w Vimie. `v` rozpoczyna zaznaczanie znakowe,
`l` je rozszerza, `:%s` zastępuje dopasowanie wyrażenia regularnego, a `zc` i `zo` zamykają i otwierają
zwinięcie `summarize`. Zmień `replacement` lub wypróbuj `effect = "morph"` w kodzie źródłowym.

W przypadku kodu wstawianego bezpośrednio podaj `lang` i przekaż treść jako `code={source}` albo jako dosłowne ciało
XML. Użyj `src="file.py"`, aby wczytać plik względem źródła sceny.
Stałe wymiary pozwalają [przewijać](elements/box.md#scrolling) lub [zawijać długie wiersze](elements/text.md).

Element `Code` domyślnie używa czcionki o stałej szerokości (monospace). `Text` domyślnie używa czcionki bezszeryfowej.

Oba akceptują listę kursorów. Numeracja wierszy i kolumn zaczyna się od 1. Kursor `"bar"`
oznacza punkt wstawiania. Kursor `"block"` domyślnie zakrywa następny znak. Ustaw `color`, `width` lub `radius`, aby dostosować dowolny z tych kształtów.

```ebi
<Text cursors={[
    TextCursor(1, 1, shape="block", color=Color("#62a0ea66")),
    TextCursor(1, 6, width=2pt, radius=1pt),
]}>Ready</Text>
```

## Łatanie i edycja

`CodeStyle`, `CodeTheme` i `CodeSpan` to nazwy rekordów zwracanych przez ich
konstruktory o tych samych nazwach. `Text.edit` i `Code.edit` domyślnie trwają `0s`.
Zwijanie i rozwijanie domyślnie trwają `100ms`. Pozostałe metody z czasem trwania domyślnie trwają `300ms`.
Ustaw `ease`, aby zmienić tempo
edycji rozłożonej w czasie. Domyślna wartość to `"spring"`.

```ebi-signature
view.edit(text?: String, font?: Font, animation: EditAnimation = "morph"): Animation
code.patch(patch?: String, src?: String, animation: EditAnimation = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: EditAnimation = "morph",
               file?: String): Animation
```

Użyj `edit(text, font=...)` na elemencie `Text` lub `Code`, aby zastąpić jego
zawartość na osi czasu. Użyj `edit(font=...)`, aby zmienić czcionkę z zachowaniem
bieżącego tekstu. W przypadku tekstu sterowanego sygnałem powiąż czcionkę z sygnałem, aby zmieniać
ją w czasie. Element `Code` podświetla zastąpioną treść w swoim bieżącym
języku. Użyj `selection.edit(code=...)`, aby zastąpić zakres kodu źródłowego, lub przekaż
ujednolicony diff jako ciąg znaków do `code.patch(patch=...)`. Każda z tych metod akceptuje
plik z nową treścią lub łatką przez `src=...` zamiast treści wstawianej bezpośrednio.
Podaj `file`, gdy diff zawiera zmiany dla wielu plików.

* `type` zachowuje wspólny prefiks zmienionego fragmentu, cofa kursor do pierwszej różnicy, a następnie wpisuje nową treść.
* `morph` przemieszcza zachowany tekst oraz wygasza i rozjaśnia znaki, które się pojawiają lub znikają.

`EditAnimation` to `"type" | "morph"`. Metody z czasem trwania przyjmują `Easing`, na przykład `"linear"` lub `"smooth"`.

## Zaznaczanie zakresu

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` wymaga selektora i unikalnego dopasowania. `ranges` zwraca wszystkie dopasowania
(może zwrócić pusty wynik); parametr `occurrence` jest dostępny tylko w `range`.

| Selektor | Znaczenie |
| --- | --- |
| `name="WorkQueue.push"` | Kwalifikowana nazwa deklaracji; działa też unikalna nazwa krótka. |
| `level=2` | Głębokość składniowa. |
| `line=24, end_line=28` | Przedział wierszy źródłowych. |
| `line=24, column=8, length=5` | Tekst w obrębie wiersza źródłowego. |
| `character=120, length=8` | Tekst pod globalnym przesunięciem znakowym. |
| `regex="return [0-9]+", occurrence=2` | Dopasowanie wyrażenia regularnego; dla nawiasów klamrowych używaj surowych ciągów znaków. |
| `within=code.range(name="WorkQueue")` | Ogranicza inny selektor do tego przedziału. |

Wiersze, kolumny, znaki i wystąpienia są liczone od 1. Selektor `end_line`
obejmuje wskazany wiersz; zwracane końce przedziałów `CodeRange` są wykluczające.
Powiązane zakresy należą do jednego widoku/rewizji. Po nałożeniu łatki wyszukaj zakres ponownie; łańcuchy
wywołań są rozwiązywane w momencie umieszczania ich animacji.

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

Pierwsze zwinięcie i rozwinięcie używają domyślnie `"collapse"` oraz `"expand"`. Widoczna
wysokość ciała zmienia się w miarę przesuwania się poniższych wierszy. Druga para używa `"fade"`,
aby płynnie przenikać między układami. Wypróbuj `alternate = "morph"`, aby przemieszczać zachowany tekst i
wygaszać lub rozjaśniać zmienione fragmenty.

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

Zwinięcia wpływają niezależnie na jeden zakres widoczności. Zaznaczenie wiersza lub wyrażenia regularnego wybiera jego
najbardziej wewnętrzny obejmujący go zakres. Te same opcje animacji działają z
`code.fold(range=selection)` i `code.unfold(range=selection)`.

`CodeStyle` akceptuje wypełnienie, tło, krycie, pogrubienie, kursywę, podkreślenie i
przekreślenie; `CodeTheme` stosuje nazwane reguły przechwytywania, a `CodeSpan` nadpisuje
jawnie wskazane zakresy źródłowe. Późniejsze rozpiętości wygrywają. `code.select()` czyści zaznaczenie;
`code.style(spans=[])` czyści nadpisania rozpiętości.

Ustaw `selection` w `CodeTheme`, aby kontrolować kolor i kanał alfa podświetlenia,
oraz `selection_radius`, aby kontrolować promień zaokrąglenia jego rogów. Użyj
`code.style(theme=..., duration=...)`, aby animować dowolną z tych zmian, gdy zakres
jest zaznaczony. Ustaw `inactive_opacity=1`, aby zachować pełne krycie otaczającego kodu.

Numery wierszy i wskaźniki zakresów są domyślnie ukryte. Animuj je za pomocą
`code.style(line_numbers=true, scope_indicators=true)`. Strzałki zakresów obracają się
wraz ze zwijaniem. Właściwość sterowana sygnałem musi być zmieniana poprzez jej wejście,
a nie przez drugi zapis stylu lub łatki.

Wbudowane języki: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON,
Bash, TOML, YAML, SQL oraz zwykły tekst. Niepoprawny wyświetlany kod pozostaje widoczny
wraz z diagnostyką składniową.
