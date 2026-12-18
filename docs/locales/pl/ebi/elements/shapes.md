# Kształty i ikony

## Ścieżki wektorowe

Użyj `Path`, aby rysować łamane, łuki okręgu oraz zamknięte kształty wektorowe. Każdy segment zaczyna się w miejscu zakończenia poprzedniego: `{to = [x, y]}` rysuje linię prostą, a `{center = [cx, cy], sweep = angle}` zatacza łuk wokół `center` (dodatnie kąty biegną zgodnie z ruchem wskazówek zegara; `360deg` rysuje pełny okrąg).

```ebi-demo-open
mut turn = 0.25

let ribbon = Path(
    position = [-145pt, 0pt],
    start = [-38pt, 34pt],
    segments = [
        { to = [-38pt, -12pt] },
        { center = [-19pt, -12pt], sweep = 180deg },
        { to = [0pt, 12pt] },
        { center = [19pt, 12pt], sweep = -180deg },
        { to = [38pt, -34pt] },
    ],
    width = 6pt,
    cap = "round",
    fill = LinearGradient(
        angle = 35deg,
        stops = [{ offset = 0, color = Color("blue2") }, { offset = 1, color = Color("green2") }]
    )
)

let arch = Path(
    position = [0pt, 0pt],
    start = [-32pt, 34pt],
    segments = [
        { to = [-32pt, -2pt] },
        { center = [0pt, -2pt], sweep = 180deg },
        { to = [32pt, 34pt] },
    ],
    closed = true,
    fill = LinearGradient(
        angle = 135deg,
        stops = [{ offset = 0, color = Color("purple2") }, { offset = 1, color = Color("purple4") }]
    )
)

let track = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }],
    closed = true,
    width = 6pt,
    fill = Color("dark2")
)
let sweep = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }, { center = [0pt, 0pt], sweep = 120deg }],
    width = 6pt,
    cap = "round",
    progress = turn,
    span = 0.25,
    fill = Color("orange3")
)

arch
track
sweep
<Animation>
    <Animation flow="sequence">
        {ribbon.create(duration = 1s)}
        {wait(400ms)}
        {ribbon.uncreate(duration = 1s)}
    </Animation>
    <Animation flow="sequence">
        {arch.scale_to(1.12, duration = 1.2s, ease = "smootherstep")}
        {arch.scale_to(1, duration = 1.2s, ease = "smootherstep")}
    </Animation>
    {animate(turn, to = 1, duration = 2.4s, ease = "linear")}
</Animation>
```

- Otwarte ścieżki domyślnie mają obrys `1pt` (`width=1pt`). Zamknięte ścieżki (`closed=true`) łączą punkt końcowy z `start` i wypełniają wnętrze, o ile nie podasz jawnej grubości obrysu `width`.
- `cap` przyjmuje `"butt"` (domyślnie), `"round"` lub `"square"`; `join` przyjmuje `"round"` (domyślnie), `"bevel"` lub `"miter"`.
- Na każdej ścieżce `Path` z obrysem `progress` (`0..1`, domyślnie `1`) ustawia czoło linii jako ułamek długości ścieżki, a `span` (`0..1`, domyślnie `1`) ogranicza widoczny ślad za nim.
- Stylizuj ścieżki za pomocą [kolorów lub gradientów liniowych](../graphics.md) i animuj je [metodami animacji](../animation.md#animation-methods), takimi jak `create()`, `write()` i `transform_to(...)`. Aby przekształcać siatki współrzędnych i łamane funkcją odwzorowania 2D, zobacz [Odkształcalne siatki i ścieżki](../charts/functions-and-data.md#deformable-grids-and-paths).

## Ślady ruchu

`TracedPath(marker, window=850ms)` rysuje przewijalny ślad podążający za ostatnim oknem `window` pozycji `marker.position` (domyślnie `1s`). Umieść `marker` po śladzie, aby był rysowany na wierzchu:

```ebi-scene
../scenes/traced_path.ebi
```

- Wyśrodkuj znacznik (`x_align={Align.Center}`, `y_align={Align.Center}`), używaj współrzędnych punktowych dla `position` i umieść oba elementy na najwyższym poziomie albo w jednym `Box` o stałym rozmiarze z `absolute` na znaczniku (utrzymuj oba poza aktywnymi listami `sig`).
- Zwiększ `samples` (domyślnie `64`) dla ciaśniejszych łuków i stylizuj obrys za pomocą `width`, `fill`, `opacity`, `cap` oraz `join`.

## Ikony

Użyj `Icon`, aby renderować skalowalne grafiki wektorowe z wbudowanych katalogów ikon Ebi, barwione przez `fill` lub [klasy narzędziowe gradientów](../graphics.md#linear-gradients):

```ebi-demo-open
mut folder_size = 56pt

let folder = <Icon
    name="document-open-symbolic"
    set="adw"
    width={folder_size}
    fill="blue2"
    position={[-135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let mail = <Icon
    name="mail"
    set="fluent"
    variant="filled"
    w-56
    fill="light1"
    position={[0pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let star = <Icon
    name="star"
    set="material"
    variant="rounded"
    w-60
    bg-linear-to-br
    from-yellow1
    to-orange3
    position={[135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>

folder
mail
star

<Animation>
    <Animation flow="sequence">
        <Animation>
            {folder.shift([0pt, -28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(-14deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 84pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
        {wait(200ms)}
        <Animation>
            {folder.shift([0pt, 28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(0deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 56pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
    </Animation>
    <Animation flow="sequence" padding_start={250ms}>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 450ms, ease = "smootherstep")}
            {mail.scale_to(0.85, duration = 450ms, ease = "smootherstep")}
        </Animation>
        <Animation>
            {mail.shift([0pt, -48pt], duration = 650ms, ease = "spring")}
            {mail.scale_to(1.32, duration = 650ms, ease = "spring")}
            {mail.fill_to(Color("green2"), duration = 650ms)}
        </Animation>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 550ms, ease = "smootherstep")}
            {mail.scale_to(1, duration = 550ms, ease = "smootherstep")}
            {mail.fill_to(Color("light1"), duration = 550ms)}
        </Animation>
    </Animation>
    <Animation padding_start={450ms}>
        <Animation flow="sequence">
            <Animation>
                {star.shift([0pt, -26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1.4, duration = 750ms, ease = "smootherstep")}
            </Animation>
            <Animation>
                {star.shift([0pt, 26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1, duration = 750ms, ease = "smootherstep")}
            </Animation>
        </Animation>
        {star.rotate_to(360deg, duration = 1.5s, ease = "smootherstep")}
    </Animation>
</Animation>
```

| `set` | Katalog | `variant` |
| --- | --- | --- |
| `"adw"` (domyślnie) | Adwaita i GNOME Icon Development Kit | `"symbolic"` (opcjonalny sufiks `-symbolic` w `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (domyślnie), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (domyślnie), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Podaj jeden wymiar (`width` lub `height`), aby skalować proporcjonalnie, albo oba, aby wyśrodkować ikonę w tym polu z zachowaniem proporcji. Możesz również wywołać `Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
