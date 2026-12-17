# Funções e dados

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

`read<List<T>>(path)` carrega registros CSV, JSON ou YAML a partir de um caminho
relativo ou URL. ([Fonte do conjunto de dados](https://vega.github.io/vega-datasets/datasets/seattle_weather/).)

## Eixos e gráficos 2D

| Construção | Desenha |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Eixos cartesianos, grades de coordenadas, guias polares ou planos complexos (`[real, imag]`). Chame `.frame()` ao montar fora de `Plot`. |
| `NumberLine`, `UnitInterval` | Um único eixo horizontal. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | `y = f(x)`, `[x, y] = f(t)` ou polar `r = f(theta)` em radianos (`progress` e `span` em `0..1` desenham curvas paramétricas/polares parciais). |
| `ax.plot_implicit_curve(f, level=0)` | Curva implícita `f(x, y) = level`. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | Polilinhas, pontos de dispersão ou barras a partir de pares `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | Área até o eixo ou até `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Derivada, integral a partir do limite inferior ou triângulo de inclinação secante. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Guias de coordenadas e rótulos. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Vetor a partir da origem, campo de setas 2D ou linhas de corrente 2D. |

- `ax.c2p([x, y])` e `ax.p2c([px, py])` convertem entre coordenadas de dados e pontos da tela.
- Defina `x_log_base` ou `y_log_base` para eixos logarítmicos (intervalos positivos) e `edge_axes=true` em `Plot` para posicionar réguas ao longo das bordas esquerda e inferior.

## Grades e caminhos deformáveis

`ax.deform_grid(f)` e `ax.deform_path(f, points=..., closed=true)` deformam
linhas de grade ou polilinhas por `f([x, y]) -> [x2, y2]` enquanto `progress`
vai de `0` a `1` (aumente `samples=32` para curvas mais fechadas):

```ebi-scene
../scenes/deform.ebi
```

## Comparar vários traços

`ax.plot_line_collection(lines, colors=..., y_offset=...)` desenha vários traços
`[x, y]` com separação vertical opcional. `ax.scatter` aceita listas de `colors`
e `radii` por ponto (ou um único `fill` e `radius`):

```ebi-scene
../scenes/dense.ebi
```

## Animar os dados

Passe sinais para `points`, `level`, `dx`, `x` ou `bandwidth` (mantendo
contagens como `bins` e `samples` inteiras), ou vincule
`sig ax = Axes(x_range=[-extent, extent])` para aplicar zoom em eixos e séries
juntos. Para funções amostradas, passe `parameter=value` para encaminhar um
argumento final `Number` ao vivo para o callback:

```ebi-scene
../scenes/live_contour.ebi
```
