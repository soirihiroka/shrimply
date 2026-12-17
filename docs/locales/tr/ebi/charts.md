# Grafikler

`Axes()` veya `NumberPlane()` ile koordinat sistemleri oluşturun; ardından
eğrileri, saçılım grafiklerini, dağılımları, ısı haritalarını veya 3B yüzeyleri
Ebi öğeleri olarak yerleştirin.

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

`[min, max, step]` aralıklarında `step`, eksenlerdeki işaret aralığını ve
çizilen fonksiyonlardaki örnekleme aralığını belirler. `x_length` ve `y_length`,
`320pt` gibi uzunluk değerleri alır.

## Paylaşılan ölçekler, kategoriler ve tarihler

Değerlerin hizalanması için `Grid(spans=...)` ve paylaşılan bir `Axis`
kullanarak `LinearScale`, `CategoryScale` veya `DateTimeScale` örneklerini
paneller arasında paylaşın:

```ebi-scene
scenes/scales.ebi
```

- `scale_input(scale, text)` kategori veya zaman damgası dizelerini sayısal veri
  koordinatlarına dönüştürür; `scale_value(scale, value)` veri değerlerini nokta
  konumlarına eşler.
- `CategoryScale(domain=["North", "South"], range=[-72pt, 72pt])` kategorileri
  `0`'dan başlayan eşit bantların ortasına hizalar.
- `DateTimeScale`, `YYYY-MM-DD` tarihlerini veya UTC cinsinden RFC 3339 zaman
  damgalarını kabul eder; `Axis` üzerindeki işaretleri `format="%Y-%m-%d"` veya
  `"%H:%M:%S%.3f"` ile biçimlendirin.

## Isı haritaları ve konturlar

`Heatmap`, `ContourPlot`, `Histogram2D` ve `Hexbin`, 2B verileri bir
`ColorScale` (`palette`: `"viridis"`, `"plasma"`, `"inferno"`, `"magma"`,
`"turbo"`, `"coolwarm"` veya `"gray"`; `normalization`: `"linear"` veya `"log"`)
ve isteğe bağlı bir `ColorBar` üzerinden eşler (`color_value(scale, value)`
doğrudan bir renk örnekler):

```ebi-scene
scenes/heatmap.ebi
```

| Grafik | Girdi verisi |
| --- | --- |
| `Heatmap` | Sayısal satırlardan oluşan dikdörtgen matris (hücre başına bir değer). |
| `ContourPlot` | Artan `levels` değerleriyle en az 2×2 örnekleme ızgarası (`filled=true` bantları doldurur). |
| `Histogram2D` | `bins=[columns, rows]` içine gruplanmış `{x, y}` kayıtları. |
| `Hexbin` | İki kaydırılmış altıgen ızgara üzerinde gruplanmış `{x, y}` kayıtları. |

## Grafik kılavuzları

- <span id="plot-functions-data-and-annotations"></span>[Fonksiyonlar ve Veriler](charts/functions-and-data.md): 2B eksenler, eğriler, deforme edilebilir ızgaralar, çoklu iz grafikleri ve canlı sinyaller.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Dağılımlar ve Seriler](charts/distributions.md): histogramlar, yoğunluk tahminleri, kutu/keman grafikleri ve çok serili grafikler.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[3B Grafikler ve Alanlar](charts/3d-plots.md): `ThreeDAxes`, yüzeyler, akım çizgileri ve vektör alanları.
