# Ekspresi Properti

Gunakan tombol kode di samping properti inspektor untuk mengendalikannya dengan
[Ebi](syntax.md). Ekspresi menerima `value` normal atau ber-keyframe milik properti tersebut
dan mengevaluasinya pada waktu klip saat ini; ekspresi terakhir menghasilkan
nilai baru.

```ebi
value + sin(t)
```

Untuk pelengkapan AI sebaris saat menyunting ekspresi di desktop, lihat
[integrasi GitHub Copilot](../editor/integrations/copilot.md).

## Menulis ekspresi

Gunakan `return` saat skrip bercabang. Tanda kurung di sekitar kondisi bersifat opsional:

```ebi
if t < 1s {
    return value
} else if t < 2s {
    return value * 2
}
value * 3
```

Gunakan `condition ? yes : no` untuk memilih nilai; hanya cabang yang terpilih yang dijalankan:

```ebi
t < 1 ? 0 : 100
```

Ekspresi properti mendukung matematika, daftar, fungsi bertipe, variabel lokal, dan [nilai bersama](variables.md#sharing-values-between-clips). Konstruksi adegan, penjadwalan animasi, pembacaan sumber daya, dan impor memerlukan [adegan Ebi](elements.md).

Misalnya, letakkan ekspresi ini pada **Position**. Di **Signals**, atur **Gain** ke jarak yang diinginkan dan pilih ekspor numerik seperti `wave` untuk **Level source**. Dengan nilai bawaan lokal, klip bergeser 25 piksel ke kanan. Ekspresi dan adegan lain dapat menggunakan `offset` sebagai sumber.

```ebi
sig level = reflect(0.25)
let gain = reflect(100)
export sig offset = level * gain
value + [offset, 0]
```

Untuk berbagi properti numerik ber-keyframe tanpa mengubahnya, tulis `export sig amount = value` pada baris pertama dan `value` pada baris terakhir.

## Nilai properti

* Angka menyediakan `value` dan `x`.
* Vektor 2D dan 3D menyediakan `value` sebagai daftar numerik berukuran tetap dan menyediakan
  `x`, `y`, serta (untuk 3D) `z`. Kembalikan daftar dengan ukuran yang sama.
* Warna menyediakan `Color` dan kanal `r`, `g`, `b`, serta `a` dalam `0..1`. Kembalikan
  warna Ebi seperti `Rgb(r, g, b, alpha=0.5)` atau `Hsv(120deg, 0.8, 1)`.
* Boolean dan teks mengembalikan `Bool` dan `String`. Untuk pilihan diskret, kembalikan
  kunci opsinya sebagai string.

Tambahkan vektor secara langsung ke posisi yang dianimasikan:

```ebi
value + [0, sin(t * 4) * 20]
```

## Nilai proyek dan waktu

* `t` adalah waktu ekspresi klip (`time` dan `local_t` adalah alias). Nilai-nilai ini
  dan `duration` menggunakan tipe `Duration` eksak milik Ebi, yang dikonversi ke
  detik saat digunakan sebagai `Number`.
* `fps` adalah laju bingkai efektif menggunakan tipe `Rate` eksak; mengalikan
  durasi dengan `fps` menghasilkan jumlah bingkai.
* `canvas_width` dan `canvas_height` memberikan dimensi kanvas proyek.
  `media_width` dan `media_height` (alias `source_width` / `source_height`)
  memberikan dimensi sumber atau kembali ke kanvas.
* `seed` adalah bilangan bulat deterministik untuk item dan waktu saat ini.

`frame_index(t, fps)` mengembalikan indeks bingkai yang menaunginya.
`timecode(frame, fps, drop_frame=false)` memformat bingkai non-negatif sebagai kode waktu
SMPTE, dan `timecode_parts` mengembalikan `{hours, minutes, seconds, frames}`:

```ebi
timecode(frame_index(t, fps), fps, drop_frame=true)
```

## Matematika dan audio

`sin`, `cos`, dan `tan` menerima radian atau sudut seperti `45deg`.
`lerp(a, b, progress)` menginterpolasi angka atau daftar numerik yang cocok. `trunc`
membuang bagian pecahan dari suatu angka.

`random()` mengembalikan sampel deterministik dalam `[-1, 1)`. `shake()` menghasilkan
derau halus pada waktu saat ini—berikan fase tak berdimensi untuk mengontrol lajunya
dan seed yang berbeda untuk sumbu yang independen:

```ebi
let phase = t * 8
value + [shake(phase, 0), shake(phase, 1)] * 12
```

`vol()` mengembalikan amplitudo puncak saat ini dari keseluruhan campuran audio dalam `0..1`.
`vol([0, 2])` memilih trek audio berbasis nol. `mouth()` dan `mouth([0, 2])`
mengikuti aturan pemilihan trek yang sama; lihat [Sinkronisasi Bibir](lip-sync.md).

## Kesalahan

Ketika ekspresi kosong, dinonaktifkan, gagal, atau mengembalikan tipe yang salah,
Shrimply akan kembali ke nilai normal atau ber-keyframe milik properti tersebut.
