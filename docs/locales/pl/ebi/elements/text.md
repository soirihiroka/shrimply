# Tekst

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

Panel stale zwęża się i rozszerza wraz ze zmianą reguł zawijania. Zwróć uwagę na spacje po *First*, podział wiersza przed *Second* oraz miejsce, w którym łamie się długie słowo.

Potrójne cudzysłowy zachowują podziały wierszy i spacje. Wywołaj `.trim()`, aby usunąć białe znaki z obu końców napisu. Użyj `r"""`, gdy chcesz, aby nawiasy klamrowe były traktowane jako dosłowny tekst.

## Wybierz regułę zawijania

Element `Text` zaczyna z regułą `whitespace-normal`. Zastosuj klasę pomocniczą do tekstu lub jego nadrzędnego elementu `Box`, albo powiąż `white_space={mode}`, aby zmieniać regułę w trakcie animacji.

| Klasa pomocnicza | Spacje i tabulatory | Jawne podziały wierszy | Zawijanie na krawędzi pola |
| --- | --- | --- | --- |
| `whitespace-normal` | Scalaj | Scalaj | Tak |
| `whitespace-pre-wrap` | Zachowuj | Zachowuj | Tak |
| `whitespace-pre-line` | Scalaj | Zachowuj | Tak |
| `whitespace-nowrap` | Scalaj | Scalaj | Nie |
| `whitespace-pre` | Zachowuj | Zachowuj | Nie |

Użyj `wrap-anywhere` lub `wrap-break-word`, aby podzielić długie słowo, które przekroczyłoby stałą szerokość. Aby przyciąć przepełnienie, użyj `overflow-x-hidden`. Element [Code](../code.md) domyślnie używa `whitespace-pre` i zachowuje numery wierszy źródłowych podczas zawijania wiersza.

## Wybierz czcionkę

Ustaw `font_size={24pt}` oraz `font={Font(["sans-serif"])}`, aby wybrać rodzinę i rozmiar czcionki.

Ustaw `font_weight={650}`, aby uzyskać grubszy tekst. Grubość przyjmuje wartości od 1 do 1000, a domyślnie wynosi 400. Czcionki zmienne mogą korzystać z grubości pośrednich między swoimi nazwanymi stylami.
