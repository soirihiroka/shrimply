# Wykresy

Twórz układy współrzędnych za pomocą `Axes()` lub `NumberPlane()`, a następnie
osadzaj krzywe, wykresy punktowe, rozkłady, mapy cieplne lub powierzchnie 3D
jako elementy Ebi.

```ebi-demo-open
let ax = NumberPlane(x_range=[-6, 6, 2], y_range=[-2, 2, 1])
let amplitude = reflect(1)
fn wave(x: Number, phase: Number): Number {
    return amplitude * sin(x + phase)
}
mut phase = 0
<Plot axes={ax}>
    {ax.plot(wave, parameter=phase, fill=Color("blue2"))}
    {ax.scatter([[0, wave(0, phase)]], radius=4pt, fill=Color("orange3"))}
</Plot>
animate(phase, to=TAU, duration=3s, ease="linear")
```

W zakresach `[min, max, step]` parametr `step` określa odstępy podziałek na
osiach oraz krok próbkowania dla rysowanych funkcji. `x_length` i `y_length`
przyjmują długości, takie jak `320pt`.

## Wspólne skale, kategorie i daty

Udostępniaj instancje `LinearScale`, `CategoryScale` lub `DateTimeScale` między
panelami, aby wyrównać wartości, używając `Grid(spans=...)` oraz wspólnej osi
`Axis`:

```ebi-scene
scenes/scales.ebi
```

- `scale_input(scale, text)` konwertuje napisy kategorii lub znaczników czasu na
  liczbowe współrzędne danych; `scale_value(scale, value)` odwzorowuje wartości
  danych na pozycje punktowe.
- `CategoryScale(domain=["North", "South"], range=[-72pt, 72pt])` wyśrodkowuje
  kategorie w równych pasmach zaczynających się od `0`.
- `DateTimeScale` akceptuje daty `YYYY-MM-DD` lub znaczniki czasu RFC 3339 w
  UTC; formatuj podziałki na `Axis` za pomocą `format="%Y-%m-%d"` lub
  `"%H:%M:%S%.3f"`.

## Mapy cieplne i warstwice

`Heatmap`, `ContourPlot`, `Histogram2D` i `Hexbin` mapują dane 2D poprzez
`ColorScale` (`palette`: `"viridis"`, `"plasma"`, `"inferno"`, `"magma"`,
`"turbo"`, `"coolwarm"` lub `"gray"`; `normalization`: `"linear"` lub `"log"`)
oraz opcjonalny `ColorBar` (`color_value(scale, value)` bezpośrednio próbkuje
kolor):

```ebi-scene
scenes/heatmap.ebi
```

| Wykres | Dane wejściowe |
| --- | --- |
| `Heatmap` | Prostokątna macierz wierszy liczbowych (jedna wartość na komórkę). |
| `ContourPlot` | Siatka próbek co najmniej 2×2 z rosnącymi `levels` (`filled=true` wypełnia pasma kolorem). |
| `Histogram2D` | Rekordy `{x, y}` pogrupowane w przedziały `bins=[columns, rows]`. |
| `Hexbin` | Rekordy `{x, y}` pogrupowane na podwójnej przesuniętej siatce sześciokątnej. |

## Przewodniki po wykresach

- <span id="plot-functions-data-and-annotations"></span>[Funkcje i dane](charts/functions-and-data.md): osie 2D, krzywe, deformowalne siatki, wykresy wielokrzywowe i żywe sygnały.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Rozkłady i serie](charts/distributions.md): histogramy, estymacje gęstości, wykresy pudełkowe/wiolinowe i wykresy wieloseryjne.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[Wykresy 3D i pola](charts/3d-plots.md): `ThreeDAxes`, powierzchnie, linie prądu i pola wektorowe.
