# Układ

`Box` to uniwersalny kontener układu i zaokrąglony prostokąt w Ebi. Rozmieszcza elementy podrzędne za pomocą przepływu flexbox, przycina i przewija przepełniającą się treść oraz współdzieli narzędzia typografii, przepełnienia i rozmiarowania z elementami [Tekst i czcionki](layout/text.md), [Kod](code.md) i [Matematyka (TeX)](layout/tex.md).

Informacje o wykończeniach powierzchni (`Material.*`) i pikselowych efektach GPU (`Effect`) na kontenerach znajdziesz w sekcji [Materiały i efekty](graphics/materials-and-effects.md). Aby rozmieszczać akcje w czasie według tego samego modelu przepływu, zobacz [Animacja](animation.md).

```ebi-demo-open
fn tiles(): List<Element> {
    return [
        <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-purple3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-orange3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-green3/>,
    ]
}

let row_count = 4
let label_height = 15pt
let section_gap = 5pt

fn caption(label: String): Element {
    return <Text text-sm height={label_height} fill="light1">{label}</Text>
}

mut compression = 0
sig row_width = 100% - 42% * compression
sig row_height = 32pt - 6pt * compression
sig column_width = 100% - 18% * compression
sig column_height = row_count * row_height + (row_count - 1) * (label_height + 2 * section_gap)

<Box w-94% h-244 p-10 gap-12 flex-row items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Box w-70% shrink-0 flex-col gap={section_gap}>
        {caption("Fixed gap")}
        <Box width={row_width} height={row_height} p-6 flex-row gap-10 items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space between")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-between items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space around")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-around items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Row growth")}
        <Box width={row_width} height={row_height} p-6 gap-10 flex-row rounded-8 bg-dark3>
            <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>
            <Box basis-48 grow h-full rounded-5 bg-purple3/>
            <Box basis-52 flex_grow={2} h-full rounded-5 bg-orange3/>
            <Box w-26 h-full shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
    <Box grow flex-col gap={section_gap}>
        {caption("Column growth")}
        <Box width={column_width} height={column_height} p-6 gap-6 flex-col items-center rounded-8 bg-dark3>
            <Box w-26 h-18 shrink-0 rounded-5 bg-blue3/>
            <Box w-26 basis-60 grow rounded-5 bg-purple3/>
            <Box w-26 basis-60 flex_grow={2} rounded-5 bg-orange3/>
            <Box w-26 h-18 shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
</Box>

wait(450ms)
animate(compression, to=1, duration=1100ms, ease="smootherstep")
wait(450ms)
animate(compression, to=0, duration=1100ms, ease="smootherstep")
```


## Rozmieszczanie elementów podrzędnych

Zwykły `Box` jest przezroczysty, wypełnia dostępną szerokość i układa elementy podrzędne pionowo. Dodanie `flex-row` (lub `flex`) przełącza na poziomy przepływ flex, a `flex-col` na pionowy przepływ flex. Kontener flex bez jawnej szerokości kurczy się do rozmiaru swojej zawartości; dodaj `w-full`, gdy ma zajmować całą szerokość rodzica.

| Klasa pomocnicza lub atrybut | Działanie |
| --- | --- |
| `flex-row` (`flex`), `flex-col` | Poziomy lub pionowy kierunek flex (`flex_direction`). |
| `gap-8`, `p-16` | Odstęp między elementami podrzędnymi (`gap`) lub wewnątrz pola (`padding`). |
| `items-start`, `items-center`, `items-end` | Wyrównanie wzdłuż osi poprzecznej (`align={Align.Center}`). |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Rozkład wzdłuż osi głównej (`justify={Justify.SpaceBetween}`). |
| `grow`, `grow-0`, `shrink`, `shrink-0`, `basis-80`, `flex-1`, `flex-none` | Rozciąganie, kurczenie i rozmiar początkowy na osi głównej (`flex_grow`, `flex_shrink`, `flex_basis`). |
| `flex-wrap` | Zawija elementy podrzędne do kolejnych wierszy, gdy zabraknie miejsca (`wrap=true`). |

## Rozmiar, wyrównanie i położenie

```ebi-demo-open
fn tile(width: Length, color: Color): Element {
    return <Box width={width} h-26 shrink-0 rounded-5 fill={color}/>
}

mut wrap_width = 100%

<Box w-94% p-12 gap-7 flex-col items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Text text-sm fill="light1">Fixed, growing, and percentage widths</Text>
    <Box w-full h-42 p-6 gap-6 flex-row rounded-8 bg-dark3>
        <Box w-66 h-full shrink-0 rounded-5 bg-blue4 flex-row items-center justify-center>
            <Text text-sm fill="light1">66pt</Text>
        </Box>
        <Box basis-48 grow h-full rounded-5 bg-purple4 flex-row items-center justify-center>
            <Text text-sm fill="light1">Grow</Text>
        </Box>
        <Box w-28% h-full rounded-5 bg-green5 flex-row items-center justify-center>
            <Text text-sm fill="light1">28%</Text>
        </Box>
    </Box>
    <Text text-sm fill="light1">Wrapping fixed-width tiles</Text>
    <Box width={wrap_width} p-6 gap-6 flex-row flex-wrap rounded-8 bg-dark3>
        {tile(50pt, Color("blue3"))}
        {tile(66pt, Color("purple3"))}
        {tile(42pt, Color("orange3"))}
        {tile(58pt, Color("green3"))}
        {tile(46pt, Color("red3"))}
        {tile(62pt, Color("yellow3"))}
    </Box>
</Box>

wait(600ms)
animate(wrap_width, to=55%, duration=900ms, ease="smootherstep")
wait(600ms)
animate(wrap_width, to=100%, duration=900ms, ease="smootherstep")
```

- `w-240` i `h-100` ustawiają rozmiary w punktach. `w-full` i `h-full` rozszerzają się do `100%` obszaru zawartości rodzica (lub płótna na najwyższym poziomie); dodaj `shrink-0` w wierszu flex, aby zapobiec kurczeniu. Klasy procentowe, takie jak `w-28%`, również działają bezpośrednio na znacznikach.
- `x_align={Align.Center}` i `y_align={Align.End}` kotwiczą element w jego obszarze, a `position={[x, y]}` przesuwa go o długości lub procenty.
- `absolute` (`position_mode="absolute"`) nakłada element bez rezerwowania miejsca w przepływie rodzica (domyślnie `relative`).
- Wywołaj `bg(Color("dark5"))` (również z reaktywnym kolorem `sig`), aby ustawić kolor tła sceny; użyj `bg(Color("transparent"))`, aby uzyskać przezroczyste nakładanie nad niższymi ścieżkami w Shrimply.

## Klasy pomocnicze stylu

Znaczniki XML akceptują zwięzłe atrybuty pomocnicze, które przekładają się bezpośrednio na typowane parametry elementów. Jawne atrybuty `name={value}` zawsze nadpisują wartości domyślne klas pomocniczych.

| Kategoria | Klasy pomocnicze | Odpowiada |
| --- | --- | --- |
| Gotowe powierzchnie | `card`, `raised`, `pill`, `suggested`, `destructive` | Wstępnie skonfigurowane `radius`, `fill` i `padding` (`card` = promień/margines wewnętrzny 12pt na `card_bg_dark`; `pill` = pełny promień + 8pt marginesu wewnętrznego). |
| Promień narożników | `rounded-none`, `rounded-sm` (4pt), `rounded` (8pt), `rounded-lg` (12pt), `rounded-xl` (18pt), `rounded-full`, `rounded-N` | `radius` w punktach (lub `"full"`). Połącz z `corner_style="continuous"` na `Box`, aby uzyskać narożniki squircle. |
| Wypełnienie i gradienty | `bg-COLOR`, `bg-linear-to-{t,tr,r,br,b,bl,l,tl}` + `from-*` / `via-*` / `to-*` | Jednolite `fill` lub `LinearGradient`; zobacz [Kolory i gradienty](graphics.md#linear-gradients). |
| Obramowania | `border` (1pt), `border-N`, `border-COLOR` | `border_width` w punktach oraz `border_color`. |
| Rozmiar i odstępy | `w-N`, `w-N%`, `w-full`, `h-N`, `h-N%`, `h-full`, `basis-N`, `p-N`, `gap-N` | `width`, `height`, `flex_basis`, `padding` i `gap`. |
| Typografia | `text-sm` (12pt), `text-base` (16pt), `text-lg` (20pt), `text-xl` (24pt), `title` (32pt), `text-COLOR` | `font_size` i `fill` tekstu; zobacz [Tekst i czcionki](layout/text.md). |
| Zawijanie i przepełnienie | `whitespace-*`, `wrap-*`, `overflow-*`, `overflow-x-*`, `overflow-y-*` | Reguły zawijania tekstu i przycinania podczas przewijania. |

## Przepełnienie i przewijanie

Ustaw `overflow` (albo `overflow_x` i `overflow_y`) na elemencie `Box`, aby przycinać elementy podrzędne i animować przesunięcia przewijania:

- `"auto"`: wyświetla pasek przewijania, gdy zawartość się przepełnia
- `"scroll"`: zawsze wyświetla pasek przewijania
- `"hidden"`: przycina zawartość i umożliwia przewijanie programowe bez paska przewijania
- `"visible"`: pozwala elementom podrzędnym wychodzić poza pole (obie osie muszą mieć wartość `"visible"`)

```ebi-demo-open
fn Row(label: String, color: String): Element {
    return <Box shrink-0 p-12 rounded-lg fill={Color(color)}>
        <Text text-lg>{label}</Text>
    </Box>
}

let viewport = <Box w-54% h-52% flex-col p-10 gap-8 rounded-xl bg-card_bg_dark
    overflow-y-auto x_align={Align.Center} y_align={Align.Center}>
    {Row("01 · Start", "blue4")}
    {Row("02 · Keep going", "purple4")}
    {Row("03 · Almost there", "green5")}
    {Row("04 · End", "orange5")}
</Box>
viewport
wait(400ms)
viewport.scroll_to(y=100%, duration=1.3s, ease="smootherstep")
wait(400ms)
viewport.scroll_to(y=0%, duration=1.3s, ease="smootherstep")
```

```ebi-signature
view.scroll_to(
    to?: List<Length, 2> | List<Percent, 2>,
    x?: Length | Percent, y?: Length | Percent,
    line?: Number, range?: CodeRange,
    align: "nearest" | "start" | "center" | "end" = "nearest",
    duration: Duration = 300ms, ease: Easing = "spring"
): Animation
```

Przekaż `to` dla obu osi, `x` lub `y` dla pojedynczej osi, albo `line` / `range` w bloku [Kod](code.md) (numery wierszy liczone od 1). Powiąż `scroll={offset}` w kilku widokach i animuj `offset` za pomocą `animate(...)`, aby przewijać je synchronicznie.

## Przypinanie i zapytania o układ

Użyj `Attach`, aby utrzymać opis, plakietkę lub etykietę przypiętą do innego elementu podczas jego ruchu, zmiany rozmiaru lub obrotu:

```ebi-signature
Attach(
    target: Element,
    child: Element,
    at: List<Percent, 2> = [50%, 50%],
    origin: List<Percent, 2> = [50%, 50%],
    offset: List<Length, 2> = [0pt, 0pt]
): Element
```

`Attach(card, badge, at=[50%, 0%], origin=[50%, 100%], offset=[0pt, -6pt])` umieszcza dolny środek `badge` 6 punktów nad górnym środkiem `card` na podstawie jej wyrównanego do osi prostokąta ograniczającego po obliczeniu układu i obrotu (z wyłączeniem przepełniających się elementów podrzędnych) i montuje oba elementy. Pozostaw `child.position` na zerze i animuj `offset` dla ruchu względnego. Interaktywne demo łączące `Attach` z przesuwającą się kamerą 2D znajdziesz w sekcji [Sceny 2D i 3D](elements/scenes.md#2d-scenes-and-cameras).

Aby sprawdzić początkową statyczną geometrię układu przed zamontowaniem (bez ścieżek animacji):

| Funkcja | Zwraca |
| --- | --- |
| `element_bounds(item, within=group)` | Punkty `{min, max}` względem środka płótna. |
| `element_anchor(item, at=[50%, 50%], within=group)` | Punkt w procentowej kotwicy na granicach `item`. |
| `local_to_world(item, point, within=group)` | Przelicza lokalne współrzędne `item` (początek w lewym górnym rogu dla `Box`) na współrzędne płótna. |
| `world_to_local(item, point, within=group)` | Odwrotne mapowanie ze współrzędnych płótna na lokalne współrzędne `item`. |

Pominięcie `within` oblicza układ `item` w izolacji.
