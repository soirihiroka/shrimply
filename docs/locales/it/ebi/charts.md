# Grafici

Costruisci sistemi di coordinate con `Axes()` o `NumberPlane()`, quindi monta
curve, grafici a dispersione, distribuzioni, mappe di calore o superfici 3D come
elementi Ebi.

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

Negli intervalli `[min, max, step]`, `step` imposta la spaziatura delle tacche
sugli assi e il passo di campionamento sulle funzioni tracciate. `x_length` e
`y_length` accettano lunghezze come `320pt`.

## Scale condivise, categorie e date

Condividi istanze di `LinearScale`, `CategoryScale` o `DateTimeScale` tra più
pannelli per allineare i valori, usando `Grid(spans=...)` e un `Axis` condiviso:

```ebi-scene
scenes/scales.ebi
```

- `scale_input(scale, text)` converte stringhe di categorie o timestamp in
  coordinate numeriche dei dati; `scale_value(scale, value)` mappa i valori dei
  dati in posizioni in punti.
- `CategoryScale(domain=["North", "South"], range=[-72pt, 72pt])` centra le
  categorie in bande uguali a partire da `0`.
- `DateTimeScale` accetta date `YYYY-MM-DD` o timestamp RFC 3339 in UTC;
  formatta le tacche su `Axis` con `format="%Y-%m-%d"` o `"%H:%M:%S%.3f"`.

## Mappe di calore e curve di livello

`Heatmap`, `ContourPlot`, `Histogram2D` e `Hexbin` mappano dati 2D tramite una
`ColorScale` (`palette`: `"viridis"`, `"plasma"`, `"inferno"`, `"magma"`,
`"turbo"`, `"coolwarm"` o `"gray"`; `normalization`: `"linear"` o `"log"`) e una
`ColorBar` opzionale (`color_value(scale, value)` campiona direttamente un
colore):

```ebi-scene
scenes/heatmap.ebi
```

| Grafico | Dati di input |
| --- | --- |
| `Heatmap` | Matrice rettangolare di righe numeriche (un valore per cella). |
| `ContourPlot` | Griglia di campionamento 2×2+ con `levels` crescenti (`filled=true` colora le bande). |
| `Histogram2D` | Record `{x, y}` raggruppati in `bins=[columns, rows]`. |
| `Hexbin` | Record `{x, y}` raggruppati su due griglie esagonali sfalsate. |

## Guide ai grafici

- <span id="plot-functions-data-and-annotations"></span>[Funzioni e dati](charts/functions-and-data.md): assi 2D, curve, griglie deformabili, grafici multi-traccia e segnali live.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Distribuzioni e serie](charts/distributions.md): istogrammi, stime di densità, diagrammi a scatola/violino e grafici multiserie.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[Grafici 3D e campi](charts/3d-plots.md): `ThreeDAxes`, superfici, linee di flusso e campi vettoriali.
