# Tex

`Tex` menyusun huruf matematika di dalam Box. Elemen ini menggunakan [RaTeX](https://github.com/erweixin/RaTeX)
dan mendukung [sintaks KaTeX](https://katex.org/docs/supported).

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

Gunakan isi markup literal untuk matematika multibaris. Dalam string Ebi, awali string
dengan `r` untuk mempertahankan tanda kurung kurawal dan tulis dua garis miring terbalik untuk setiap garis miring terbalik LaTeX,
seperti pada `Tex(r"\\sum_{i=1}^n i")`. Ebi menggunakan gaya tampilan secara baku.
Tanda dolar tunggal atau `\(…\)` memilih gaya sebaris. Gunakan `display=false` untuk mengatur
gaya sebaris secara eksplisit. `font_size` mengatur ukuran matematika, `color` mengatur warna tinta rumus,
dan `fill` mengatur latar belakang Box. Opsi Box seperti padding dan perataan
berlaku untuk seluruh rumus.

Atur `font` ke `"math"` (nilai baku), `"serif"`, `"sans-serif"`, atau `"monospace"`.
`font_weight` memilih ketebalan bawaan terdekat, dengan `400` untuk reguler dan
`700` untuk tebal. Pengaturan ini berlaku untuk glif matematika tanpa gaya. Simbol yang tidak tercakup
menggunakan rupa huruf matematika standarnya, dan rupa huruf monospace bawaan memiliki satu ketebalan.
Gunakan perintah seperti `\mathcal{F}` dan `\mathbb{R}` untuk memberi gaya pada masing-masing simbol.

Gunakan `.select(part=...)` untuk menyorot fragmen matematika dan `.select()` untuk menghapus
sorotan. Berikan rumus baru ke `.edit(...)` untuk mengganti seluruhnya, atau tambahkan
`part=` untuk mengganti satu fragmen. `occurrence=2` menargetkan fragmen kedua yang cocok
sesuai urutan sumber. Pilih fragmen yang lengkap, seperti `x^2`, `\alpha`,
atau `\frac{1}{2}`. Penyuntingan mempertahankan fragmen yang tidak berubah tetap bersama saat persamaan
disusun ulang. Pembatas menyesuaikan ukuran mengikuti rumus, dan tinta pengganti memudar masuk setelah
tinta lama memudar keluar. Penyuntingan akan menghapus pilihan.
