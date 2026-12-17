# Tekst

`Text` renderuje stylowaną, wielowierszową typografię, która uczestniczy w [układzie Box](../layout.md) i obsługuje animowane edycje treści, zmiany czcionek oraz widoczne kursory.

```ebi-demo-open
let sample = """
First   line.
Second line with several words.
AnExtraordinarilyLongWord
""".trim()

mut mode: "normal" | "pre-wrap" | "nowrap" | "pre-line" = "normal"
mut breaking: "normal" | "anywhere" = "normal"
mut panel_width = 300pt
let heading = <Text font_size={20pt} fill="blue2" position={[0pt,-90pt]}>{mode} · {breaking}</Text>
let panel = <Box width={panel_width} height={145pt} p-16 rounded-lg bg-card_bg_dark
    white_space={mode} overflow_wrap={breaking} overflow-x-hidden
    x_align={Align.Center} y_align={Align.Center}>
    <Text font_size={18pt} text={sample} />
</Box>
panel
heading

let resize = <Animation flow="sequence">
    {animate(panel_width, to=185pt, duration=1.4s, ease="smootherstep")}
    {animate(panel_width, to=300pt, duration=1.4s, ease="smootherstep")}
</Animation>

<Animation>
    {resize.repeat(3)}
    <Animation flow="sequence">
        {wait(800ms)}
        {animate(mode, to="pre-wrap", duration=0s)}
        {wait(1.6s)}
        {animate(breaking, to="anywhere", duration=0s)}
        {wait(1.2s)}
        {animate(mode, to="nowrap", duration=0s)}
        {wait(1.3s)}
        {animate(mode, to="pre-line", duration=0s)}
        {wait(1.5s)}
        {animate(mode, to="normal", duration=0s)}
        {animate(breaking, to="normal", duration=0s)}
    </Animation>
</Animation>
```


## Zawijanie i białe znaki

`Text` domyślnie używa `whitespace-normal` (podczas gdy [Kod](../code.md) domyślnie używa `whitespace-pre`). Zastosuj klasę pomocniczą bezpośrednio do `Text`, odziedzicz ją z otaczającego `Box` albo powiąż `white_space={mode}`, aby przełączać dynamicznie:

| Klasa pomocnicza | Spacje i tabulatory | Jawne podziały wierszy | Zawijanie na krawędzi pola |
| --- | --- | --- | --- |
| `whitespace-normal` | Zwiń | Zwiń | Tak |
| `whitespace-pre-wrap` | Zachowaj | Zachowaj | Tak |
| `whitespace-pre-line` | Zwiń | Zachowaj | Tak |
| `whitespace-nowrap` | Zwiń | Zwiń | Nie |
| `whitespace-pre` | Zachowaj | Zachowaj | Nie |

Dodaj `wrap-anywhere` lub `wrap-break-word` (`overflow_wrap`), aby dzielić długie tokeny przekraczające stałą szerokość, oraz `overflow-x-hidden`, aby przycinać przepełnienie poziome.

## Czcionki i grubości

- `Font(["Bricolage Grotesque", "sans-serif"])` określa uporządkowany stos zapasowy zainstalowanych, wbudowanych lub zdalnych czcionek Google Fonts albo względną ścieżkę do pliku czcionki. `Text` domyślnie używa `Font(["sans-serif"])`; [Kod](../code.md) domyślnie używa `Font(["monospace"])`.
- Ustaw `font_size={24pt}` (lub `text-sm`, `text-base`, `text-lg`, `text-xl`, `title`) oraz `font_weight={650}` (od `1` do `1000`, domyślnie `400`; czcionki zmienne płynnie interpolują grubości pośrednie).
- Ustaw `fill="light1"`, `text-blue2` lub [gradient liniowy](../graphics.md#linear-gradients).

## Edycja tekstu i kursory

Użyj `.edit(...)`, aby zastąpić napis lub `Font` elementu `Text` na osi czasu, i dołącz wartości `TextCursor`, aby wyświetlić jeden lub więcej kursorów `(row, column)` liczonych od 1:

```ebi-demo-open
let line = <Text font_size={28pt} font_weight={650} fill="light1"
    x_align={Align.Center} y_align={Align.Center}>Draft cut</Text>
line
wait(450ms)
line.edit("Draft timeline", animation="type", duration=650ms)
wait(450ms)
line.edit("Final timeline", animation="morph", duration=650ms)
wait(500ms)
```

```ebi-signature
text.edit(
    text?: String,
    font?: Font,
    animation: "morph" | "type" = "morph",
    duration: Duration = 0s,
    ease: Easing = "spring"
): Animation

TextCursor(
    row: Number,
    column: Number,
    shape: "bar" | "block" = "bar",
    color?: Color,
    width?: Length,
    radius?: Length
): TextCursor
```

- `"type"` zachowuje wspólny prefiks, cofa usuwanie do pierwszej różnicy i wpisuje nowe znaki.
- `"morph"` przesuwa pozostałe znaki na ich nowe pozycje, jednocześnie wygaszając i rozjaśniając dodane oraz usunięte znaki.
- Wywołaj `line.edit(font=new_font)` bez `text`, aby podmienić czcionki w miejscu (lub powiąż `font={sig_font}`, gdy sam tekst jest sterowany sygnałem).
- Przekaż `cursors=[TextCursor(1, 1, shape="block", color=Color("#62a0ea66"))]` do `Text` lub [Kod](../code.md) (`"bar"` oznacza punkt wstawiania; `"block"` zakrywa komórkę znaku).
