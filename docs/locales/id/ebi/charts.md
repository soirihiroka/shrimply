# Grafik

Bangun sistem koordinat dengan `Axes()` atau `NumberPlane()`, lalu pasang kurva,
plot sebar, distribusi, peta panas, atau permukaan 3D sebagai elemen Ebi.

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

Pada rentang `[min, max, step]`, `step` menentukan jarak tanda skala pada sumbu
dan jarak pengambilan sampel pada fungsi yang digambar. `x_length` dan
`y_length` menerima satuan panjang seperti `320pt`.

## Skala bersama, kategori, dan tanggal

Bagikan instans `LinearScale`, `CategoryScale`, atau `DateTimeScale` di beberapa
panel agar nilai tetap sejajar, menggunakan `Grid(spans=...)` dan `Axis`
bersama:

```ebi-scene
scenes/scales.ebi
```

- `scale_input(scale, text)` mengonversi string kategori atau stempel waktu
  menjadi koordinat data numerik; `scale_value(scale, value)` memetakan nilai
  data ke posisi titik.
- `CategoryScale(domain=["North", "South"], range=[-72pt, 72pt])` memusatkan
  kategori dalam pita yang sama lebarnya mulai dari `0`.
- `DateTimeScale` menerima tanggal `YYYY-MM-DD` atau stempel waktu RFC 3339
  dalam UTC; format tanda skala pada `Axis` dengan `format="%Y-%m-%d"` atau
  `"%H:%M:%S%.3f"`.

## Peta panas dan kontur

`Heatmap`, `ContourPlot`, `Histogram2D`, dan `Hexbin` memetakan data 2D melalui
`ColorScale` (`palette`: `"viridis"`, `"plasma"`, `"inferno"`, `"magma"`,
`"turbo"`, `"coolwarm"`, atau `"gray"`; `normalization`: `"linear"` atau `"log"`)
serta `ColorBar` opsional (`color_value(scale, value)` mengambil sampel warna
secara langsung):

```ebi-scene
scenes/heatmap.ebi
```

| Grafik | Data masukan |
| --- | --- |
| `Heatmap` | Matriks persegi panjang berisi baris numerik (satu nilai per sel). |
| `ContourPlot` | Kisi sampel minimal 2×2 dengan `levels` menaik (`filled=true` mengisi pita warna). |
| `Histogram2D` | Rekaman `{x, y}` yang dikelompokkan ke `bins=[columns, rows]`. |
| `Hexbin` | Rekaman `{x, y}` yang dikelompokkan pada dua kisi heksagonal bergeser. |

## Panduan grafik

- <span id="plot-functions-data-and-annotations"></span>[Fungsi dan Data](charts/functions-and-data.md): sumbu 2D, kurva, kisi yang dapat dideformasi, plot multi-jejak, dan sinyal langsung.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Distribusi dan Seri](charts/distributions.md): histogram, estimasi kepadatan, plot kotak/biola, dan grafik multi-seri.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[Plot 3D dan Medan](charts/3d-plots.md): `ThreeDAxes`, permukaan, garis arus, dan medan vektor.
