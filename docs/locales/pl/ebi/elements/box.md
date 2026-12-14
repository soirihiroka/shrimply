# Box i układ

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

Gdy rozmiary kontenerów się zmieniają, `gap-10` utrzymuje odstęp 10 punktów między kafelkami w pierwszym wierszu.
`justify-between` umieszcza dostępną przestrzeń między kafelkami. Przy
`justify-around` zewnętrzne odstępy są o połowę węższe niż odstępy między kafelkami.

W przykładach rozciągania niebieski i zielony kafelek zachowują swój rozmiar w osi głównej dzięki
`shrink-0`. Fioletowy i pomarańczowy kafelek zaczynają od swoich rozmiarów `basis-*` i
kurczą się, gdy zabraknie miejsca. Gdy jest miejsce na wzrost, pomarańczowy zajmuje dwa razy więcej
dodatkowej przestrzeni niż fioletowy. Zmienia to szerokości w wierszu i wysokości w kolumnie.

Użyj [Animacji](../animation.md), aby rozplanować czas odtwarzania akcji. Jej odstępy i dopełnienia wykorzystują czasy trwania.

## Rozmieszczanie elementów podrzędnych

Element `Box` jest domyślnie przezroczysty i układa swoje elementy podrzędne pionowo. Zwykły `Box` wypełnia dostępną szerokość, a swoją wysokość dopasowuje do zawartości. Użyj `flex-row` dla układu poziomego lub `flex-col` dla pionowego układu elastycznego. Kontener flex bez określonej szerokości dopasowuje się do swojej zawartości w ramach dostępnej szerokości. Dodaj `w-full`, aby wypełnić tę przestrzeń.

| Przydatne atrybuty | Efekt |
| --- | --- |
| `gap-8`, `p-16` | Dodają odstęp między elementami podrzędnymi lub wokół zawartości. |
| `items-start`, `items-center`, `items-end` | Wyrównują elementy podrzędne w osi poprzecznej. |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Rozmieszczają elementy podrzędne wzdłuż osi głównej. |
| `grow`, `shrink`, `basis-80` | Kontrolują sposób, w jaki element podrzędny wykorzystuje dostępną przestrzeń. |
| `flex-wrap` | Rozpoczyna nowy wiersz lub kolumnę, gdy zabraknie miejsca na elementy podrzędne. |

## Rozmiar i położenie elementów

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

Pierwszy kafelek zachowuje szerokość 66 punktów. Drugi zaczyna od bazy 48 punktów i rozszerza się na wolną przestrzeń. Trzeci zaczyna od 28% szerokości zawartości wiersza. W drugim wierszu `flex-wrap` przenosi kafelki do nowych linii w miarę zwężania się kontenera.

Użyj `w-240` lub `h-100`, aby ustawić rozmiar w punktach. Podobnie jak w Tailwind, `w-full` to skrót od `width={100%}`. Wykorzystuje on szerokość zawartości elementu nadrzędnego po odliczeniu dopełnienia albo szerokość płótna w przypadku elementu najwyższego poziomu. W wierszu flex element może się skurczyć, aby podzielić się przestrzenią z elementami równorzędnymi. Użyj `shrink-0`, gdy element musi zachować pełną szerokość.

Użyj `width={60%}` dla innych wartości procentowych lub `h-full`, aby wypełnić ustaloną wysokość elementu nadrzędnego. Jawne atrybuty nadpisują klasy narzędziowe.

Użyj `x_align={Align.Center}` lub `y_align={Align.End}`, aby wyrównać sam element. `position={[x, y]}` przesuwa go. Element podrzędny z `absolute` może nakładać się na elementy równorzędne bez zajmowania miejsca w układzie. Informacje o przycinanym, przewijanym kontenerze znajdziesz w sekcji [Przewijanie](#scrolling).

## Materiały powierzchni

Element `Box` przyjmuje atrybut `material` wraz ze swoimi standardowymi atrybutami układu.
`corner_style="continuous"` łagodzi przejście od każdej prostej krawędzi
w narożnik.

```ebi-demo-open
fn<sig> sheen(ctx: ShaderContext, sig sweep: Number, shade: Color, shine: Color): Color {
    let light = max(0, 1 - 4 * abs(ctx.u - 0.45 * ctx.v - sweep))
    return Rgb(
        lerp(shade.to_rgb().red, shine.to_rgb().red, light),
        lerp(shade.to_rgb().green, shine.to_rgb().green, light),
        lerp(shade.to_rgb().blue, shine.to_rgb().blue, light),
    )
}

mut progress = 0.12
sig sweep = -0.42 + 1.46 * progress
let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("yellow1").alpha(24%))
let press_example = <Box w-full h-108 rounded-18 corner_style="continuous" fill="purple5"/>
let highlight = sheen(sweep = sweep, shade = Color("dark4"), shine = Color("blue1"))

<Box w-full h-full p-14 gap-10 flex-row items-center fill="dark4">
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Glass</Text>
        <Box w-full h-108 rounded-14 flex-row items-center justify-center fill="dark3" overflow="hidden">
            <Box absolute w-full h-full p-6 gap-5 flex-row>
                <Box flex-1 h-full rounded-3 fill="orange1"/>
                <Box flex-1 h-full rounded-3 fill="blue2"/>
                <Box flex-1 h-full rounded-3 fill="green1"/>
                <Box flex-1 h-full rounded-3 fill="purple2"/>
                <Box flex-1 h-full rounded-3 fill="yellow1"/>
            </Box>
            <Box w-76% h-66% rounded-18 corner_style="continuous" material={glass}/>
        </Box>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Press ripple</Text>
        {press_example}
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader = highlight)}/>
    </Box>
</Box>

<Animation flow="parallel">
    {press_example.ripple(tint = Color("purple1").alpha(85%), origin = [0.27, 0.58], grain = 0.65)}
    {animate(progress, to = 1, duration = 1.8s, ease = "linear")}
</Animation>
wait(350ms)
```

- `Material.glass` próbkuje wcześniejsze rysunki w tej samej warstwie. Załamuje
  i rozmywa tło. Podświetlona krawędź i ciemniejsze fazowanie reagują na
  jasność zabarwionego tła. Ustaw `blur` jako odchylenie standardowe rozmycia
  Gaussa w punktach, a `refraction` jako maksymalne załamanie w punktach.
  Zmień kanał alfa odcienia, aby dostosować jego intensywność.
- `Material.shader` uruchamia funkcję GPU bezpośrednio na powierzchni kontenera.
  Powiązany argument `sig` aktualizuje shader wraz ze zmianą sygnału.
  Zobacz [Funkcje GPU](../functions.md#gpu-functions), aby poznać pola `ShaderContext`.

### Papier

`Material.paper` tworzy drobne włókna i subtelny szum gradientowy na gładkim
arkuszu. Ustaw `color` dla bazowego odcienia arkusza, `grain` od 0 do 1 dla
intensywności faktury oraz `scale` od 0.01 do 100 dla rozmiaru tekstury.
Wykończenie przesuwa się i obraca wraz ze swoim kontenerem.

Ustaw `seed` jako liczbę całkowitą, aby uzyskać powtarzalny wzór. Wartości ułamkowe
łączą sąsiednie wzory. Niebieski papier poniżej animuje `seed` od 0
do 2 i z powrotem.

```ebi-demo-open
let white = Material.paper()
let blue = Color("blue1")
mut seed = 0
sig blue_paper = Material.paper(color = blue, seed = seed)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Paper</Text>
        <Box w-full h-144 rounded-4 material={white}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Blue paper</Text>
        <Box w-full h-144 rounded-4 material={blue_paper}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-144 rounded-4 material={Material.eggshell(color = blue)}/>
    </Box>
</Box>

animate(seed, to = 2, duration = 3s, ease = "linear")
animate(seed, to = 0, duration = 3s, ease = "linear")
```

### Skorupka jajka

`Material.eggshell` nadaje powierzchni drobnoziarniste wykończenie z delikatnym
zróżnicowaniem tonalnym pod ziarnami. Prawa próbka wykorzystuje ten sam odcień niebieskiego co
papier obok niej. Materiał ten przyjmuje te same parametry: `color`, `grain` i `scale`.

### Marmur

`Material.marble` rysuje kamień z delikatnym żyłkowaniem. `color` i `vein` przyjmują domyślnie
wartości Adwaita `light1` oraz `light5`. `contrast` określa intensywność żyłek od 0 do 1
(domyślnie 0.35). `scale` ustawia rozmiar wzoru od 0.01 do 100 —
większe wartości dają szersze odstępy. Żyłki pozostają przypisane do kontenera podczas jego
przesuwania lub obracania.

```ebi-demo-open
let cool = Material.marble(color = Color("blue1"), vein = Color("blue5"), contrast = 0.65)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-128 rounded-8 material={Material.marble()}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Blue marble</Text>
        <Box w-full h-128 rounded-8 material={cool}/>
    </Box>
</Box>
```

### Kreskowanie

`Material.hatches` rysuje nakładające się wiązki cienkich kresek tuszu na
wypełnieniu kontenera. Domyślnie umieszcza 50 kresek na 100 punktów, każdą o szerokości
0,45 punktu, w różnych kierunkach wokół `45deg`. Zmień `density`, aby dostosować
odstępy, `width`, aby dostosować grubość, oraz `length`, aby przeskalować
wiązki. `roughness` różnicuje kierunki kresek od 0 do 1. Ustaw
`crosshatch = false`, aby użyć pojedynczego zestawu kierunków.

```ebi-demo-open
let ink = Color("dark4").alpha(72%)
<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-128 rounded-8 fill="light2" material={Material.hatches(color = ink)}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">One main angle</Text>
        <Box w-full h-128 rounded-8 fill="light2"
            material={Material.hatches(color = ink, crosshatch = false)}/>
    </Box>
</Box>
```

## Efekty fali

`box.ripple()` odtwarza przejściową falę nacisku na powierzchni kontenera. Zaczyna się w punkcie
`origin`, który domyślnie znajduje się na środku. Użyj `[0, 0]` dla lewego górnego rogu
lub `[1, 1]` dla prawego dolnego. Ustaw `tint`, aby zmienić kolor, oraz
`grain=0`, aby usunąć iskrzenie na krawędziach.

Domyślnie trwa `825ms` z krzywą nacisku `fast_out_slow_in` znaną z systemu Android
i liniowym zanikaniem. Ustaw `duration`, aby przeskalować obie fazy, lub podaj
`ease`, aby sterować falą w trakcie całego efektu. Krzywa łagodzenia może być
nazwą, taką jak `"linear"`, albo skalarną krzywą [Curve](../types/curves.md), która mapuje
znormalizowany czas na postęp fali od 0 do 1.

## Przewijanie

Ustaw `overflow` (lub `overflow_x` i `overflow_y`) na elemencie `Box`, aby przycinać elementy podrzędne
i animować pozycję przewijania:

- `"auto"` — pokaż pasek przewijania, gdy zawartość wykracza poza obszar
- `"scroll"` — zawsze pokazuj pasek przewijania
- `"hidden"` — przytnij zawartość i przewijaj programowo
- `"visible"` — pozwól elementom podrzędnym wychodzić poza kontener (obie osie muszą mieć wartość `"visible"`)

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

Użyj `to` dla obu osi, `x` lub `y` dla pojedynczej osi albo `line` / `range` z
elementem [Code](../code.md) (numery linii zaczynają się od 1). Ustaw `scroll={offset}` na
wielu widokach i animuj `offset` za pomocą `animate(...)`, aby przewijać je synchronicznie.
