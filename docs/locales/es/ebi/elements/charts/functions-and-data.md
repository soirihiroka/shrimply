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

Las observaciones aparecen gradualmente año por año. Cada punto empareja la temperatura mínima y máxima diaria de una de las 1461 observaciones meteorológicas de Seattle entre 2012 y 2015. [Datos de la NOAA a través de Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

`read<List<WeatherDay>>` acepta una ruta relativa al proyecto o una URL HTTP(S).
Ebi usa la extensión de la ruta de la URL para seleccionar el formato de datos. Una caché
acotada en memoria reutiliza las descargas entre recargas en caliente. Al reiniciar la sesión
se vuelven a obtener.
En un navegador, el servidor debe permitir solicitudes de origen cruzado cuando se encuentra en un
origen diferente.

| Usa | Para dibujar |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Ejes cartesianos, una cuadrícula rectangular, guías polares o un plano complejo. Llama a `frame()` para mostrarlo. |
| `NumberLine`, `UnitInterval` | Un único eje horizontal etiquetado. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | Una función, una función que devuelve `[x, y]` o un radio como función de un ángulo en radianes. |
| `ax.plot_implicit_curve(f)` | Un conjunto de nivel como `x*x + y*y - 1 = 0`, con `level=0` de forma predeterminada. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | Una línea, marcadores o barras. Cada par de coordenadas es `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | Área hasta el eje o hasta `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Una derivada, una integral desde el extremo inferior del rango o una secante con elevación y avance. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Guías y anotaciones. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Una flecha desde el origen, flechas muestreadas de un campo vectorial o trayectorias a través de ese campo. |

Usa `ax.c2p([x, y])` para posicionar un elemento de Ebi a partir de datos. Usa
`ax.p2c([x, y])` para la operación inversa. Para un eje logarítmico, establece
`x_log_base` o `y_log_base` y usa extremos de rango positivos. En un plano
complejo, pasa `[real, imaginary]`.

Establece `edge_axes=true` en `Plot` para colocar las reglas y las etiquetas de marcas a lo largo de
los bordes izquierdo e inferior. La cuadrícula se dibuja detrás de las series.

Pasa una señal a `points` en `ax.plot_line_graph` o `ax.scatter` para mover los datos. Para un gráfico de funciones, pasa un segundo `Number` al callback con `parameter=` como en el [ejemplo de onda](../charts.md). Las curvas y contornos muestreados conservan los puntos calculados en su construcción. Puedes animar la posición, rotación, escala u opacidad del elemento resultante.
