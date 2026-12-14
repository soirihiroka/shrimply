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

As observações surgem gradualmente, um ano de cada vez. Cada ponto combina a mínima e a máxima diária de uma das 1.461 observações meteorológicas de Seattle entre 2012 e 2015. [Dados da NOAA via Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

`read<List<WeatherDay>>` aceita um caminho relativo ao projeto ou uma URL HTTP(S).
O Ebi usa a extensão do caminho da URL para selecionar o formato de dados. Um cache em memória com limite de tamanho reutiliza downloads entre recarregamentos a quente (hot reloads). Reiniciar a sessão os busca novamente.
Em um navegador, o servidor deve permitir buscas entre origens (cross-origin) quando estiver em uma origem diferente.

| Use | Para desenhar |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Eixos cartesianos, uma grade retangular, guias polares ou um plano complexo. Chame `frame()` para exibi-lo. |
| `NumberLine`, `UnitInterval` | Um único eixo horizontal com rótulos. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | Uma função, uma função que retorna `[x, y]` ou um raio em função do ângulo em radianos. |
| `ax.plot_implicit_curve(f)` | Um conjunto de nível como `x*x + y*y - 1 = 0`, com `level=0` por padrão. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | Uma linha, marcadores ou barras. Cada par de coordenadas é `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | Área até o eixo ou até `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Uma derivada, uma integral a partir da extremidade inferior do intervalo ou uma secante com variação vertical e horizontal. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Guias e anotações. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Uma seta a partir da origem, setas amostradas de um campo vetorial ou trajetórias através desse campo. |

Use `ax.c2p([x, y])` para posicionar um elemento do Ebi a partir dos dados. Use
`ax.p2c([x, y])` para o inverso. Para um eixo logarítmico, defina
`x_log_base` ou `y_log_base` e use extremidades de intervalo positivas. Em um plano
complexo, passe `[real, imaginary]`.

Defina `edge_axes=true` em `Plot` para posicionar as réguas e os rótulos das marcas ao longo das
bordas esquerda e inferior. A grade é desenhada atrás das séries.

Passe um sinal para `points` em `ax.plot_line_graph` ou `ax.scatter` para mover os dados. Para um gráfico de função, passe um segundo `Number` para a função de retorno com `parameter=`, como no [exemplo da onda](../charts.md). Curvas amostradas e contornos mantêm os pontos calculados na construção. Você pode animar a posição, a rotação, a escala ou a opacidade do elemento resultante.
