# Zmienne

```ebi-demo-open
mut level = 0.25
let track_width = 252pt
sig bar_width = track_width * level
sig diameter = 32pt + 88pt * level
sig angle = 180deg * level

<Box flex-col items-center gap-12 x_align={Align.Center} y_align={Align.Center}>
    <Box width={track_width} h-120>
        <Box absolute width={diameter} height={diameter} rounded-full bg-green3
            position={[-25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
        <Box absolute w-84 h-54 rounded-6 bg-orange2 rotation={angle}
            position={[25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
    </Box>
    <Text font_size={36pt} font_weight={650} fill="light1">{level:.0%}</Text>
    <Box width={track_width} h-8 rounded-full bg-dark3>
        <Box absolute width={bar_width} h-full rounded-full bg-blue3
            x_align={Align.Start} y_align={Align.Center} />
    </Box>
</Box>

animate(level, to=0.9, duration=1.4s, ease="smootherstep")
animate(level, to=0.25, duration=1.4s, ease="smootherstep")
```


## Wiązania i reaktywność

Ebi udostępnia trzy formy wiązań:

- `let` przechwytuje niemutowalny zrzut bieżącej wartości.
- `mut` tworzy mutowalne wejście, które możesz przypisać ponownie lub sterować
  nim za pomocą `animate(...)`.
- `sig` definiuje reaktywny sygnał wyprowadzany z innych wejść, który
  aktualizuje się automatycznie przy każdej ich zmianie.

Nazwy standardowe są chronione, a przesłanianie wiązania z otaczającego zakresu
jest błędem.

Atrybuty elementów zachowują aktywne wyrażenia. Użyj `let saved = level`, gdy
potrzebujesz zrzutu zamiast aktywnej zależności. Wyrażenia sygnałów muszą być
czyste, a dwie animacje nie mogą jednocześnie zapisywać do tego samego wejścia
`mut`.

Informacje o przekazywaniu i zwracaniu aktywnych sygnałów w funkcjach znajdziesz w
sekcji [Parametry i wartości zwracane sygnałów](functions.md#signal-parameters-and-returns).
Informacje o animacji sygnałów klatkami kluczowymi znajdziesz w sekcji
[Krzywe](types/curves.md).

## Wejścia refleksyjne

`reflect(default, key=..., label=...)` udostępnia typowane wejście czasu
wykonania w zakresie modułu, dzięki czemu wartości można regulować w inspektorze
Shrimply, w piaskownicy przeglądarkowej lub przez
[CLI](cli.md#reflected-input-overrides):

```ebi-demo
let title = reflect("Opening titles")
let accent = reflect(Color("blue3"), key="palette.accent", label="Accent Color")
let max_lines: Option<Number> = reflect(None)
let opacity: Percent<0%, 100%, 5%> = reflect(50%)
let style = { fill=reflect(Color("light1")), radius=reflect(12pt) }
{title=title, colors=[accent, style.fill], max_lines=max_lines, opacity=opacity, style=style}
```


### Ograniczone typy liczbowe i jednostki

`Percent<0%, 100%, 5%>` deklaruje w tej kolejności: wartość minimalną
(włącznie), wartość maksymalną (włącznie) oraz krok kontrolki w inspektorze.
Wszystkie trzy argumenty używają jednostki typu bazowego — na przykład
`Number<0.25, 3, 0.05>` dla prędkości odtwarzania lub `Duration<0s, 2s, 50ms>`
dla opóźnienia. Jawna wartość, taka jak `53%`, nadal jest poprawna w ramach
tych granic, a Ebi sprawdza granice zarówno dla wartości domyślnych, jak i
nadpisań.

Nazwij dowolny z argumentów, aby ustawić je niezależnie. Na przykład
`Length<step=1pt>` pozostawia długość nieograniczoną i nadaje kontrolce w
inspektorze przyrost 1 pt. `Length<12pt, step=1pt>` ustawia również minimum.
Pominięte granice i przyrosty korzystają z ustawień typu bazowego.

### Zasady refleksji

- Domyślne klucze mają postać `relative/file.ebi::variable_name` (wraz ze
  ścieżkami zagnieżdżonych pól, np. `style.fill`). Ustaw jawnie `key="..."`, aby
  zachować stabilność zapisanych nadpisań przy zmianie nazw zmiennych;
  zduplikowane klucze powodują błąd.
- `reflect` musi wykonać się dokładnie raz w zasięgu modułu, poza funkcjami pomocniczymi, pętlami i rozgałęzieniami. W deklaracji `sig` musi stanowić cały inicjalizator; obliczenia umieść w osobnym sygnale.

### Udostępnianie wartości między klipami

W Shrimply zapis `let gain = reflect(100)` udostępnia klipowi edytowalną stałą. Użyj `sig level = reflect(0.25)`, gdy wejście ma również przyjmować połączenie. Wartość domyślna stanowi wartość lokalną, dopóki jej nie nadpiszesz ani nie podłączysz źródła.

Poprzedź instrukcję `let` lub `sig` najwyższego poziomu słowem `export`, aby udostępnić jej wartość innym klipom. Na przykład ta scena eksportuje zmieniającą się liczbę oraz edytowalny kolor.

```ebi
export let accent = reflect(Color("red"))
mut progress = 0
export sig wave = progress * 0.5
<Box w-100 h-100 fill={accent} opacity={wave}/>
animate(progress, to=1, duration=2s)
```

W inspektorze **Signals** klipu odbierającego wybierz zgodny eksport z menu **source** danego wejścia. Menu zawiera sceny oraz [wyrażenia właściwości](expressions.md) z tej samej sekwencji i wyklucza połączenia tworzące cykl. Shrimply próbkuje źródło w bieżącym czasie sekwencji, używając własnego zegara klipu źródłowego. Wybierz **Local**, aby rozłączyć i przywrócić wartość lokalną. Brakujący eksport jest oznaczany jako **Unavailable**, dopóki nie rozłączysz połączenia lub nie wybierzesz zamiennika.
