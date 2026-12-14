# Bentuk dan Ikon

Gunakan `Path` untuk menggambar garis, busur, lingkaran, dan bentuk tertutup. Setiap segmen dimulai dari titik akhir sebelumnya. Garis menamai titik akhirnya dengan `to`. Busur menamai `center` dan `sweep`-nya. Jarak dari titik saat ini ke pusat menentukan jari-jari. Sudut positif menyapu searah jarum jam, sudut negatif menyapu berlawanan arah jarum jam, dan 360 derajat membentuk lingkaran penuh.

```ebi-demo-open
Path(start = [-52pt, -24pt], segments = [
    {to = [0pt, -24pt]},
    {center = [0pt, 0pt], sweep = 90deg},
    {to = [24pt, 32pt]},
], width = 6pt, cap = "round", fill = Color("blue2"))

Path(position = [95pt, 0pt], start = [24pt, 0pt],
    segments = [{center = [0pt, 0pt], sweep = 360deg}],
    closed = true, fill = Color("purple3"))
```

Jalur terbuka menggunakan goresan 1pt secara bawaan. Atur `width` untuk mengubahnya. Jalur tertutup menyambungkan titik pertama dan terakhirnya serta mengisi area tertutup kecuali Anda mengatur lebar goresan. `cap` menerima `"butt"` (bawaan), `"round"`, atau `"square"`. `join` menerima `"round"` (bawaan), `"bevel"`, atau `"miter"`.

Gunakan [warna dan gradien](../types/colors.md) untuk isian dan [metode animasi](../animation.md#animation-methods) untuk memindahkan atau memunculkan jalur. Gunakan `Box` untuk elemen persegi panjang yang juga memerlukan tata letak atau sudut membulat.

## Ikon

Gunakan `Icon` untuk menggambar dari kumpulan ikon bawaan. Gunakan `fill` atau utilitas gradien untuk mewarnai karya grafis, termasuk goresannya. Ikon berupa jalur vektor dan ikut diskalakan bersama adegan.

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Karya grafis | `variant` |
| --- | --- | --- |
| `adw` (bawaan) | Adwaita dan GNOME Icon Development Kit | `symbolic` |
| `fluent` | Microsoft Fluent UI System Icons | `regular` (bawaan), `filled`, `light` |
| `material` | Google Material Symbols | `outlined` (bawaan), `rounded`, `sharp`, `outlined-filled`, `rounded-filled`, `sharp-filled` |

Nama Adwaita menerima akhiran opsional `-symbolic`. Fluent dan Material menggunakan nama seperti `mail`, `arrow_left`, dan `calendar_month`. Ketersediaan bervariasi menurut ikon dan varian. API mendukung karya grafis berbasis jalur, dan melaporkan galat untuk ikon yang memerlukan gambar tertanam atau efek SVG.

Secara bawaan, ikon menggunakan ukuran sumbernya. Atur `width` atau `height` untuk mengubah ukurannya secara proporsional. Jika keduanya diatur, karya grafis dipusatkan di dalam bingkai dan mempertahankan rasio aspeknya. Ikon menerima properti tata letak dan animasi elemen seperti biasa, termasuk opasitas, rotasi, dan skala. Anda juga dapat memanggil `Icon("search", set = "material", width = 24pt, fill = Color("blue2"))`.
