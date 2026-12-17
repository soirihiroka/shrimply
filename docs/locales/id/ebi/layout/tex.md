# Matematika

`Tex` menyusun notasi matematika di dalam [Box](../layout.md) menggunakan [RaTeX](https://github.com/erweixin/RaTeX) dengan [sintaksis KaTeX](https://katex.org/docs/supported).

```ebi-demo-open
let equation = <Tex font_size={24pt} x_align={Align.Center} y_align={Align.Center}>
    \mathbf{A} = \begin{pmatrix} x^2 & \alpha \\ \beta & \frac{1}{2} \end{pmatrix}
</Tex>
equation.write(duration=750ms)
equation.select(part=r"\\alpha", color=Color("blue2"), duration=350ms)
wait(350ms)
equation.edit(r"\\sqrt{y_1}", part=r"\\alpha", duration=900ms)
wait(650ms)
```

## Penataan huruf dan fon

- Tulis LaTeX multibaris langsung sebagai isi XML dari `<Tex>...</Tex>`. Saat meneruskan ekspresi string, gunakan string mentah (`r"..."`) agar tanda kurung kurawal tetap literal dan gandakan setiap garis miring terbalik LaTeX, seperti `Tex(r"\\sum_{i=1}^n i")`.
- `Tex` menggunakan gaya blok secara bawaan (`display=true`). Bungkus matematika sebaris dengan `$...$` / `\(...\)` atau teruskan `display=false`.
- `font_size` menskalakan rumus, `color` mengatur warna tinta matematika, sedangkan `fill`, `padding`, dan perataan mengonfigurasi `Box` pembungkusnya.
- Atur `font` ke `"math"` (bawaan), `"serif"`, `"sans-serif"`, atau `"monospace"`, dan `font_weight` ke `400` (reguler) atau `700` (tebal) untuk glif tanpa gaya. Perintah LaTeX eksplisit seperti `\mathcal{F}` dan `\mathbb{R}` selalu menggunakan jenis huruf simbol khusus miliknya.

## Memilih dan menyunting fragmen

- Panggil `equation.select(part=r"\\alpha", color=Color("blue2"))` untuk mewarnai sub-ekspresi utuh (seperti `x^2`, `\alpha`, atau `\frac{1}{2}`), dan `equation.select()` untuk menghapus sorotan. Teruskan `occurrence=2` untuk menargetkan kecocokan kedua dalam urutan sumber.
- Panggil `equation.edit(new_formula)` untuk mengganti seluruh ekspresi, atau tambahkan `part=...` (dan secara opsional `occurrence=...`) untuk mengganti satu fragmen saja. Fragmen yang tidak berubah meluncur mulus ke posisi barunya, pembatas berubah ukuran secara berkesinambungan, tinta pengganti muncul perlahan setelah tinta lama memudar, dan sorotan aktif apa pun dibersihkan otomatis.

## Mencocokkan suku antar penyuntingan

Teruskan `matches=[{from=..., to=...}]` ke `equation.edit(...)` untuk mengarahkan bagaimana suku-suku saling berpadanan antara rumus lama dan rumus baru. String biasa memilih kemunculan pertama; `{part="x", occurrence=2}` memilih kemunculan tertentu. Fragmen yang dicocokkan pada tiap sisi harus terlihat, utuh, dan tidak saling tumpang tindih:

```ebi-scene
../scenes/tex_matching.ebi
```
