# Grafik

Mulailah dengan `Axes()` untuk grafik atau `NumberPlane()` untuk kisi. Koordinat yang sama
menempatkan kurva, penanda, panduan, dan label. Visual-visual tersebut adalah
elemen Ebi yang dapat Anda tempatkan dan animasikan.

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

Ubah **Amplitudo** untuk melihat kurva dan penanda bergerak bersama. Keduanya mengambil
koordinatnya dari sinyal yang sama. Memindahkan
`Plot` akan memindahkan sumbu serta seluruh anaknya secara bersamaan. Setiap seri juga dapat
dipasang dan dianimasikan sebagai elemen yang berdiri sendiri. Sebuah plot menggunakan
rentang sumbu-x kecuali Anda memberikan `x_range` terpisah. Untuk sumbu, nilai rentang ketiga
adalah langkah tanda skala. Dalam rentang pencuplikan plot, nilai ini mengontrol langkah
pencuplikan. Panjang Ebi seperti `320pt` menetapkan `x_length` dan `y_length`.

## Panduan grafik

- <span id="plot-functions-data-and-annotations"></span>[Fungsi dan data](charts/functions-and-data.md) membahas sumbu, kurva, titik, dan anotasi.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Distribusi](charts/distributions.md) membahas histogram, estimasi kepadatan, dan plot statistik.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[Plot 3D](charts/3d-plots.md) membahas lintasan 3D, permukaan, medan aliran, dan medan vektor.
