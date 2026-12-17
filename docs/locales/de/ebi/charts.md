# Diagramme

Erstelle Koordinatensysteme mit `Axes()` oder `NumberPlane()` und hänge Kurven,
Streudiagramme, Verteilungen, Heatmaps oder 3D-Flächen als Ebi-Elemente ein.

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

In `[min, max, step]`-Bereichen legt `step` den Abstand der Achsenstriche und
die Abtastschrittweite für geplottete Funktionen fest. `x_length` und `y_length`
akzeptieren Längenangaben wie `320pt`.

## Gemeinsame Skalen, Kategorien und Daten

Teile `LinearScale`-, `CategoryScale`- oder `DateTimeScale`-Instanzen über
mehrere Felder hinweg, damit Werte exakt ausgerichtet bleiben – mit
`Grid(spans=...)` und einer gemeinsamen `Axis`:

```ebi-scene
scenes/scales.ebi
```

- `scale_input(scale, text)` wandelt Kategorie- oder Zeitstempel-Zeichenketten
  in numerische Datenkoordinaten um; `scale_value(scale, value)` bildet
  Datenwerte auf Punktpositionen ab.
- `CategoryScale(domain=["North", "South"], range=[-72pt, 72pt])` zentriert
  Kategorien in gleichmäßigen Bändern beginnend bei `0`.
- `DateTimeScale` akzeptiert `YYYY-MM-DD`-Daten oder RFC-3339-Zeitstempel in
  UTC; formatiere Achsenstriche auf `Axis` mit `format="%Y-%m-%d"` oder
  `"%H:%M:%S%.3f"`.

## Heatmaps und Konturen

`Heatmap`, `ContourPlot`, `Histogram2D` und `Hexbin` bilden 2D-Daten über eine
`ColorScale` (`palette`: `"viridis"`, `"plasma"`, `"inferno"`, `"magma"`,
`"turbo"`, `"coolwarm"` oder `"gray"`; `normalization`: `"linear"` oder `"log"`)
und eine optionale `ColorBar` ab (`color_value(scale, value)` fragt eine Farbe
direkt ab):

```ebi-scene
scenes/heatmap.ebi
```

| Diagramm | Eingabedaten |
| --- | --- |
| `Heatmap` | Rechteckige Matrix aus numerischen Zeilen (ein Wert pro Zelle). |
| `ContourPlot` | Abtastgitter ab 2×2 mit aufsteigenden `levels` (`filled=true` füllt Bänder farbig). |
| `Histogram2D` | `{x, y}`-Datensätze, gruppiert in `bins=[columns, rows]`. |
| `Hexbin` | `{x, y}`-Datensätze, gruppiert über zwei versetzte Sechseckgitter. |

## Diagramm-Leitfäden

- <span id="plot-functions-data-and-annotations"></span>[Funktionen und Daten](charts/functions-and-data.md): 2D-Achsen, Kurven, verformbare Gitter, Mehrfachkurven und Live-Signale.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Verteilungen und Datenreihen](charts/distributions.md): Histogramme, Dichteschätzungen, Box-/Violin-Plots und Mehrfachreihen-Diagramme.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[3D-Plots und Felder](charts/3d-plots.md): `ThreeDAxes`, Flächen, Stromlinien und Vektorfelder.
