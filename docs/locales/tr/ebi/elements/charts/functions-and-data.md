# Fonksiyonlar ve Veriler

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

Gözlemler her seferinde bir yıl olacak şekilde belirir. Her nokta, Seattle'ın 2012 ile 2015 yılları arasındaki 1.461 hava durumu gözleminden birinin günlük en düşük ve en yüksek sıcaklığını eşleştirir. [Vega Datasets üzerinden NOAA verileri](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

`read<List<WeatherDay>>` projeye göreli bir yol veya bir HTTP(S) URL'si kabul eder.
Ebi, veri biçimini seçmek için URL'nin yol uzantısını kullanır. Sınırlı bir
bellek içi önbellek, sıcak yeniden yüklemeler arasında indirmeleri yeniden kullanır. Oturumu yeniden başlatmak
verileri tekrar getirir.
Tarayıcıda, sunucu farklı bir kökende olduğunda kökenler arası getirme işlemlerine
izin vermelidir.

| Kullanım | Çizilecek öğe |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Kartezyen eksenler, dikdörtgen ızgara, kutupsal kılavuzlar veya karmaşık düzlem. Göstermek için `frame()` çağırın. |
| `NumberLine`, `UnitInterval` | Tek bir etiketli yatay eksen. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | Bir fonksiyon, `[x, y]` döndüren bir fonksiyon veya radyan cinsinden açının fonksiyonu olarak bir yarıçap. |
| `ax.plot_implicit_curve(f)` | Varsayılan olarak `level=0` ile `x*x + y*y - 1 = 0` gibi bir düzey kümesi. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | Bir çizgi, işaretçiler veya çubuklar. Her koordinat çifti `[x, y]` şeklindedir. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | Eksene veya `bounded_function` eğrisine kadar olan alan. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Bir türev, alt aralık uç noktasından itibaren bir integral veya yükseliş ve yatay değişimle bir kesen. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Kılavuzlar ve açıklamalar. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Orijinden bir ok, bir vektör alanından örneklenen oklar veya bu alan boyunca yörüngeler. |

Bir Ebi öğesini veriden konumlandırmak için `ax.c2p([x, y])` kullanın. Tersi için
`ax.p2c([x, y])` kullanın. Logaritmik bir eksen için
`x_log_base` veya `y_log_base` ayarlayın ve pozitif aralık uç noktaları kullanın. Karmaşık bir
düzlemde `[real, imaginary]` geçirin.

Cetvelleri ve işaret etiketlerini sol ve alt kenarlar boyunca yerleştirmek için `Plot` üzerinde `edge_axes=true` ayarlayın.
Izgara, serilerin arkasında çizilir.

Verileri hareket ettirmek için `ax.plot_line_graph` veya `ax.scatter` üzerindeki `points` parametresine bir sinyal geçirin. Bir fonksiyon grafiği için, [dalga örneğinde](../charts.md) olduğu gibi `parameter=` ile geri çağırma işlevine ikinci bir `Number` geçirin. Örneklenen eğriler ve konturlar, oluşturma sırasında hesaplanan noktaları korur. Ortaya çıkan öğenin konumunu, döndürmesini, ölçeğini veya opaklığını canlandırabilirsiniz.
