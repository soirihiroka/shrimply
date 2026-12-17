# Bentuk dan Ikon

## Path vektor

Gunakan `Path` untuk menggambar poligaris, busur lingkaran, dan bentuk vektor tertutup. Setiap segmen dimulai dari titik akhir segmen sebelumnya: `{to = [x, y]}` menggambar garis lurus, dan `{center = [cx, cy], sweep = angle}` menyapu busur mengelilingi `center` (sudut positif bergerak searah jarum jam; `360deg` menggambar lingkaran penuh).

```ebi-demo-open
mut head = 0.25

Path(start=[-110pt, -24pt], segments=[
    {to=[-58pt, -24pt]},
    {center=[-58pt, 0pt], sweep=90deg},
    {to=[-34pt, 32pt]},
], width=6pt, cap="round", fill=Color("blue2"))

Path(position=[18pt, 0pt], start=[26pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, fill=Color("purple3"))

Path(position=[102pt, 0pt], start=[28pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, width=5pt, cap="round", progress=head, span=0.35, fill=Color("orange3"))

animate(head, to=1, duration=1.8s, ease="linear")
```

- Path terbuka secara bawaan menggunakan goresan `1pt` (`width=1pt`). Path tertutup (`closed=true`) menghubungkan titik akhir kembali ke `start` dan mengisi bagian dalamnya kecuali Anda menetapkan `width` goresan secara eksplisit.
- `cap` menerima `"butt"` (bawaan), `"round"`, atau `"square"`; `join` menerima `"round"` (bawaan), `"bevel"`, atau `"miter"`.
- Pada `Path` bergoresan mana pun, `progress` (`0..1`, bawaan `1`) memosisikan ujung terdepan sebagai pecahan dari panjang path dan `span` (`0..1`, bawaan `1`) membatasi jejak yang terlihat di belakangnya.
- Beri gaya path dengan [warna atau gradien linier](../graphics.md) dan animasikan dengan [metode animasi](../animation.md#animation-methods) seperti `create()`, `write()`, dan `transform_to(...)`. Untuk melengkungkan kisi koordinat dan poligaris dengan fungsi pemetaan 2D, lihat [Kisi dan path yang dapat dideformasi](../charts/functions-and-data.md#deformable-grids-and-paths).

## Jejak gerak

`TracedPath(marker, window=850ms)` menggambar jejak yang dapat dicari waktunya mengikuti rentang `window` terakhir dari `marker.position` (bawaan `1s`). Pasang `marker` setelah jejak agar digambar di atasnya:

```ebi-scene
../scenes/traced_path.ebi
```

- Pusatkan penanda (`x_align={Align.Center}`, `y_align={Align.Center}`), gunakan koordinat poin untuk `position`, dan tempatkan kedua elemen di tingkat teratas atau di dalam satu `Box` berukuran tetap dengan `absolute` pada penanda (jauhkan keduanya dari daftar `sig` langsung).
- Tingkatkan `samples` (bawaan `64`) untuk tikungan yang lebih tajam, dan atur gaya goresan dengan `width`, `fill`, `opacity`, `cap`, dan `join`.

## Ikon

Gunakan `Icon` untuk merender karya seni vektor yang dapat diskalakan dari katalog ikon bawaan Ebi, diwarnai dengan `fill` atau [utilitas gradien](../graphics.md#linear-gradients):

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Katalog | `variant` |
| --- | --- | --- |
| `"adw"` (bawaan) | Adwaita dan GNOME Icon Development Kit | `"symbolic"` (akhiran `-symbolic` opsional pada `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (bawaan), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (bawaan), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Atur satu dimensi (`width` atau `height`) untuk menskalakan secara proporsional, atau atur keduanya untuk memusatkan ikon di dalam kotak tersebut sambil mempertahankan rasio aspek. Anda juga dapat memanggil `Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
