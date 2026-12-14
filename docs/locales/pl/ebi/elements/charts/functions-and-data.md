# Funkcje i dane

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

Obserwacje pojawiają się stopniowo, po jednym roku naraz. Każda kropka zestawia dzienną temperaturę minimalną i maksymalną z jednej z 1461 obserwacji pogodowych w Seattle z lat 2012–2015. [Dane NOAA przez Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

Funkcja `read<List<WeatherDay>>` przyjmuje ścieżkę względną względem projektu lub adres URL HTTP(S). Ebi używa rozszerzenia ścieżki w adresie URL do wyboru formatu danych. Ograniczona pamięć podręczna w pamięci operacyjnej ponownie wykorzystuje pobrane pliki podczas przeładowań na gorąco. Ponowne uruchomienie sesji pobiera je na nowo.
W przeglądarce serwer musi zezwalać na żądania między domenami, jeśli znajduje się pod innym adresem pochodzenia.

| Użyj | Aby narysować |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Osie kartezjańskie, siatkę prostokątną, linie pomocnicze układu biegunowego lub płaszczyznę zespoloną. Wywołaj `frame()`, aby je wyświetlić. |
| `NumberLine`, `UnitInterval` | Pojedynczą opisaną oś poziomą. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | Funkcję, funkcję zwracającą `[x, y]` lub promień jako funkcję kąta w radianach. |
| `ax.plot_implicit_curve(f)` | Zbiór poziomicowy, taki jak `x*x + y*y - 1 = 0`, z domyślną wartością `level=0`. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | Linię, znaczniki lub słupki. Każda para współrzędnych to `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | Obszar do osi lub do funkcji `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Pochodną, całkę od dolnego krańca zakresu lub sieczną z przyrostem pionowym i poziomym. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Linie pomocnicze i adnotacje. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Strzałkę z początku układu współrzędnych, strzałki próbkowane z pola wektorowego lub trajektorie w tym polu. |

Użyj `ax.c2p([x, y])`, aby ustawić element Ebi na podstawie danych. Użyj `ax.p2c([x, y])` do operacji odwrotnej. Dla osi logarytmicznej ustaw `x_log_base` lub `y_log_base` i podaj dodatnie krańce zakresu. Na płaszczyźnie zespolonej przekaż `[real, imaginary]`.

Ustaw `edge_axes=true` w `Plot`, aby umieścić podziałki i etykiety znaczników wzdłuż lewej i dolnej krawędzi. Siatka jest rysowana pod seriami danych.

Przekaż sygnał do `points` w `ax.plot_line_graph` lub `ax.scatter`, aby wprawić dane w ruch. W przypadku wykresu funkcji przekaż drugą wartość `Number` do funkcji zwrotnej za pomocą `parameter=`, tak jak w [przykładzie z falą](../charts.md). Próbkowane krzywe i kontury zachowują punkty obliczone podczas tworzenia. Możesz animować położenie, obrót, skalę lub krycie wynikowego elementu.
