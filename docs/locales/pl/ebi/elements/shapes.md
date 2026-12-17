# Kształty i ikony

## Ścieżki wektorowe

Użyj `Path`, aby rysować łamane, łuki okręgu oraz zamknięte kształty wektorowe. Każdy segment zaczyna się w miejscu zakończenia poprzedniego: `{to = [x, y]}` rysuje linię prostą, a `{center = [cx, cy], sweep = angle}` zatacza łuk wokół `center` (dodatnie kąty biegną zgodnie z ruchem wskazówek zegara; `360deg` rysuje pełny okrąg).

```ebi-demo-open
mut head = 0.25

Path(start=[-110pt, -24pt], segments=[
    {to=[-58pt, -24pt]},
    {center=[-58pt, 0pt], sweep=90deg},
    {to=[-34pt, 32pt]},
], width=6pt, cap="round", fill=Color("blue2"))

Path(position=[18pt, 0pt], start=[26pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, fill=Color("purple3"))

Path(position=[102pt, 0pt], start=[28pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, width=5pt, cap="round", progress=head, span=0.35, fill=Color("orange3"))

animate(head, to=1, duration=1.8s, ease="linear")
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
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Katalog | `variant` |
| --- | --- | --- |
| `"adw"` (domyślnie) | Adwaita i GNOME Icon Development Kit | `"symbolic"` (opcjonalny sufiks `-symbolic` w `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (domyślnie), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (domyślnie), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Podaj jeden wymiar (`width` lub `height`), aby skalować proporcjonalnie, albo oba, aby wyśrodkować ikonę w tym polu z zachowaniem proporcji. Możesz również wywołać `Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
