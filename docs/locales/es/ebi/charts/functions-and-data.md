# Funciones y datos

```ebi-demo-open
type WeatherDay = {
    date: String, precipitation: Number, temp_max: Number,
    temp_min: Number, wind: Number, weather: String
}
let url = "https://raw.githubusercontent.com/vega/vega/main/docs/data/seattle-weather.csv"
let days = read<List<WeatherDay>>(url)
let ax = NumberPlane(x_range=[-10, 20, 5], y_range=[-5, 40, 5], x_length=330pt, y_length=200pt)
let dates = days.map(fn (day: WeatherDay): String { return day.date })
let points = days.map(fn (day: WeatherDay): List<Number, 2> {
    return [day.temp_min, day.temp_max]
})
let years = [2012, 2013, 2014, 2015].map(fn (year: Number): Element {
    let start = dates.bisect_left("{year}-01-01")
    let end = dates.bisect_left("{year + 1}-01-01")
    return ax.scatter(points.slice(start=start, end=end), radius=1.5pt, fill=Color("blue2"))
})
<Plot axes={ax} edge_axes={true}/>
<Text text="Daily high (°C)" position={[-165pt, -116pt]} font_size={12pt}/>
<Text text="Daily low (°C)" position={[0pt, 125pt]} font_size={12pt}/>
for observations in years {
    observations.fade_in(duration=500ms)
}
wait(1200ms)
years.fade_out(duration=500ms)
```

`read<List<T>>(path)` carga registros CSV, JSON o YAML desde una ruta relativa o
una URL. ([Fuente del conjunto de datos](https://vega.github.io/vega-datasets/datasets/seattle_weather/).)

## Ejes y gráficos 2D

| Construcción | Dibuja |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Ejes cartesianos, cuadrículas de coordenadas, guías polares o planos complejos (`[real, imag]`). Llama a `.frame()` al montar fuera de `Plot`. |
| `NumberLine`, `UnitInterval` | Un único eje horizontal. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | `y = f(x)`, `[x, y] = f(t)` o polar `r = f(theta)` en radianes (`progress` y `span` en `0..1` dibujan curvas paramétricas/polares parciales). |
| `ax.plot_implicit_curve(f, level=0)` | Curva implícita `f(x, y) = level`. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | Polilíneas, puntos de dispersión o barras a partir de pares `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | Área hasta el eje o hasta `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Derivada, integral desde el límite inferior o triángulo de pendiente secante. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Guías de coordenadas y etiquetas. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Vector desde el origen, campo de flechas 2D o líneas de corriente 2D. |

- `ax.c2p([x, y])` y `ax.p2c([px, py])` convierten entre coordenadas de datos y puntos del lienzo.
- Usa `x_log_base` o `y_log_base` para ejes logarítmicos (rangos positivos), y `edge_axes=true` en `Plot` para colocar reglas a lo largo de los bordes izquierdo e inferior.

## Cuadrículas y trazados deformables

`ax.deform_grid(f)` y `ax.deform_path(f, points=..., closed=true)` deforman
líneas de cuadrícula o polilíneas según `f([x, y]) -> [x2, y2]` a medida que
`progress` va de `0` a `1` (aumenta `samples=32` para curvas más cerradas):

```ebi-scene
../scenes/deform.ebi
```

## Comparar múltiples trazos

`ax.plot_line_collection(lines, colors=..., y_offset=...)` dibuja múltiples
trazos `[x, y]` con separación vertical opcional. `ax.scatter` acepta listas de
`colors` y `radii` por punto (o un único `fill` y `radius`):

```ebi-scene
../scenes/dense.ebi
```

## Animar los datos

Pasa señales a `points`, `level`, `dx`, `x` o `bandwidth` (manteniendo enteros
los recuentos como `bins` y `samples`), o vincula
`sig ax = Axes(x_range=[-extent, extent])` para hacer zoom en ejes y series a la
vez. En funciones muestreadas, pasa `parameter=value` para reenviar un argumento
final `Number` en vivo a la función de retorno:

```ebi-scene
../scenes/live_contour.ebi
```
