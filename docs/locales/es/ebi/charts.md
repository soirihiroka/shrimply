# Gráficos

Construye sistemas de coordenadas con `Axes()` o `NumberPlane()`, y luego monta
curvas, gráficos de dispersión, distribuciones, mapas de calor o superficies 3D
como elementos de Ebi.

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

En los rangos `[min, max, step]`, `step` define el espaciado de las marcas en
los ejes y el paso de muestreo de las funciones trazadas. `x_length` y
`y_length` aceptan longitudes como `320pt`.

## Escalas compartidas, categorías y fechas

Comparte instancias de `LinearScale`, `CategoryScale` o `DateTimeScale` entre
paneles para que los valores queden alineados, usando `Grid(spans=...)` y un
`Axis` compartido:

```ebi-scene
scenes/scales.ebi
```

- `scale_input(scale, text)` convierte cadenas de categorías o marcas de tiempo
  en coordenadas numéricas de datos; `scale_value(scale, value)` asigna valores
  de datos a posiciones en puntos.
- `CategoryScale(domain=["North", "South"], range=[-72pt, 72pt])` centra las
  categorías en bandas iguales empezando en `0`.
- `DateTimeScale` acepta fechas `YYYY-MM-DD` o marcas de tiempo RFC 3339 en UTC;
  da formato a las marcas de `Axis` con `format="%Y-%m-%d"` o `"%H:%M:%S%.3f"`.

## Mapas de calor y contornos

`Heatmap`, `ContourPlot`, `Histogram2D` y `Hexbin` asignan datos 2D mediante una
`ColorScale` (`palette`: `"viridis"`, `"plasma"`, `"inferno"`, `"magma"`,
`"turbo"`, `"coolwarm"` o `"gray"`; `normalization`: `"linear"` o `"log"`) y una
`ColorBar` opcional (`color_value(scale, value)` muestrea un color
directamente):

```ebi-scene
scenes/heatmap.ebi
```

| Gráfico | Datos de entrada |
| --- | --- |
| `Heatmap` | Matriz rectangular de filas numéricas (un valor por celda). |
| `ContourPlot` | Cuadrícula de muestreo de 2×2 o mayor con `levels` ascendentes (`filled=true` rellena las bandas). |
| `Histogram2D` | Registros `{x, y}` agrupados en `bins=[columns, rows]`. |
| `Hexbin` | Registros `{x, y}` agrupados sobre cuadrículas hexagonales dobles desplazadas. |

## Guías de gráficos

- <span id="plot-functions-data-and-annotations"></span>[Funciones y datos](charts/functions-and-data.md): ejes 2D, curvas, cuadrículas deformables, gráficos con múltiples trazos y señales en vivo.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Distribuciones y series](charts/distributions.md): histogramas, estimaciones de densidad, diagramas de caja/violín y gráficos multiserie.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[Gráficos 3D y campos](charts/3d-plots.md): `ThreeDAxes`, superficies, líneas de corriente y campos vectoriales.
