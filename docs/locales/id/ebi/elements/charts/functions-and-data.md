# Fungsi dan Data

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

Pengamatan muncul perlahan satu tahun pada satu waktu. Setiap titik memasangkan suhu terendah dan tertinggi harian dari salah satu dari 1.461 pengamatan cuaca Seattle antara tahun 2012 dan 2015. [Data NOAA melalui Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

`read<List<WeatherDay>>` menerima jalur relatif terhadap proyek atau URL HTTP(S).
Ebi menggunakan ekstensi jalur URL untuk memilih format data. Cache dalam memori yang
terbatas menggunakan ulang unduhan di seluruh *hot reload*. Memulai ulang sesi akan
mengambilnya kembali.
Di peramban, server harus mengizinkan pengambilan lintas asal (*cross-origin*) jika
berada di asal yang berbeda.

| Gunakan | Untuk menggambar |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Sumbu Kartesius, kisi persegi panjang, panduan polar, atau bidang kompleks. Panggil `frame()` untuk menampilkannya. |
| `NumberLine`, `UnitInterval` | Satu sumbu horizontal berlabel. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | Suatu fungsi, fungsi yang mengembalikan `[x, y]`, atau jari-jari sebagai fungsi sudut dalam radian. |
| `ax.plot_implicit_curve(f)` | Himpunan level seperti `x*x + y*y - 1 = 0`, dengan `level=0` secara bawaan. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | Garis, penanda, atau batang. Setiap pasangan koordinat adalah `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | Luas terhadap sumbu atau terhadap `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Turunan, integral dari titik ujung rentang bawah, atau garis sekan dengan kenaikan dan pergeseran. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Panduan dan anotasi. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Panah dari titik asal, panah yang disampel dari medan vektor, atau lintasan melalui medan tersebut. |

Gunakan `ax.c2p([x, y])` untuk memposisikan elemen Ebi dari data. Gunakan
`ax.p2c([x, y])` untuk kebalikannya. Untuk sumbu logaritmik, atur
`x_log_base` atau `y_log_base` dan gunakan titik ujung rentang bernilai positif. Pada
bidang kompleks, teruskan `[real, imaginary]`.

Atur `edge_axes=true` pada `Plot` untuk menempatkan penggaris dan label tanda centang di
sepanjang tepi kiri dan bawah. Kisi digambar di belakang seri data.

Teruskan sinyal ke `points` pada `ax.plot_line_graph` atau `ax.scatter` untuk memindahkan data. Untuk plot fungsi, teruskan `Number` kedua ke dalam *callback* dengan `parameter=` seperti pada [contoh gelombang](../charts.md). Kurva dan kontur yang disampel mempertahankan titik-titik yang dihitung saat konstruksi. Anda dapat menganimasikan posisi, rotasi, skala, atau opasitas dari elemen yang dihasilkan.
