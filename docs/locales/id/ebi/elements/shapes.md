# Bentuk dan Ikon

## Path vektor

Gunakan `Path` untuk menggambar poligaris, busur lingkaran, dan bentuk vektor tertutup. Setiap segmen dimulai dari titik akhir segmen sebelumnya: `{to = [x, y]}` menggambar garis lurus, dan `{center = [cx, cy], sweep = angle}` menyapu busur mengelilingi `center` (sudut positif bergerak searah jarum jam; `360deg` menggambar lingkaran penuh).

```ebi-demo-open
mut turn = 0.25

let ribbon = Path(
    position = [-145pt, 0pt],
    start = [-38pt, 34pt],
    segments = [
        { to = [-38pt, -12pt] },
        { center = [-19pt, -12pt], sweep = 180deg },
        { to = [0pt, 12pt] },
        { center = [19pt, 12pt], sweep = -180deg },
        { to = [38pt, -34pt] },
    ],
    width = 6pt,
    cap = "round",
    fill = LinearGradient(
        angle = 35deg,
        stops = [{ offset = 0, color = Color("blue2") }, { offset = 1, color = Color("green2") }]
    )
)

let arch = Path(
    position = [0pt, 0pt],
    start = [-32pt, 34pt],
    segments = [
        { to = [-32pt, -2pt] },
        { center = [0pt, -2pt], sweep = 180deg },
        { to = [32pt, 34pt] },
    ],
    closed = true,
    fill = LinearGradient(
        angle = 135deg,
        stops = [{ offset = 0, color = Color("purple2") }, { offset = 1, color = Color("purple4") }]
    )
)

let track = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }],
    closed = true,
    width = 6pt,
    fill = Color("dark2")
)
let sweep = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }, { center = [0pt, 0pt], sweep = 120deg }],
    width = 6pt,
    cap = "round",
    progress = turn,
    span = 0.25,
    fill = Color("orange3")
)

arch
track
sweep
<Animation>
    <Animation flow="sequence">
        {ribbon.create(duration = 1s)}
        {wait(400ms)}
        {ribbon.uncreate(duration = 1s)}
    </Animation>
    <Animation flow="sequence">
        {arch.scale_to(1.12, duration = 1.2s, ease = "smootherstep")}
        {arch.scale_to(1, duration = 1.2s, ease = "smootherstep")}
    </Animation>
    {animate(turn, to = 1, duration = 2.4s, ease = "linear")}
</Animation>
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
mut folder_size = 56pt

let folder = <Icon
    name="document-open-symbolic"
    set="adw"
    width={folder_size}
    fill="blue2"
    position={[-135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let mail = <Icon
    name="mail"
    set="fluent"
    variant="filled"
    w-56
    fill="light1"
    position={[0pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let star = <Icon
    name="star"
    set="material"
    variant="rounded"
    w-60
    bg-linear-to-br
    from-yellow1
    to-orange3
    position={[135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>

folder
mail
star

<Animation>
    <Animation flow="sequence">
        <Animation>
            {folder.shift([0pt, -28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(-14deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 84pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
        {wait(200ms)}
        <Animation>
            {folder.shift([0pt, 28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(0deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 56pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
    </Animation>
    <Animation flow="sequence" padding_start={250ms}>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 450ms, ease = "smootherstep")}
            {mail.scale_to(0.85, duration = 450ms, ease = "smootherstep")}
        </Animation>
        <Animation>
            {mail.shift([0pt, -48pt], duration = 650ms, ease = "spring")}
            {mail.scale_to(1.32, duration = 650ms, ease = "spring")}
            {mail.fill_to(Color("green2"), duration = 650ms)}
        </Animation>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 550ms, ease = "smootherstep")}
            {mail.scale_to(1, duration = 550ms, ease = "smootherstep")}
            {mail.fill_to(Color("light1"), duration = 550ms)}
        </Animation>
    </Animation>
    <Animation padding_start={450ms}>
        <Animation flow="sequence">
            <Animation>
                {star.shift([0pt, -26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1.4, duration = 750ms, ease = "smootherstep")}
            </Animation>
            <Animation>
                {star.shift([0pt, 26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1, duration = 750ms, ease = "smootherstep")}
            </Animation>
        </Animation>
        {star.rotate_to(360deg, duration = 1.5s, ease = "smootherstep")}
    </Animation>
</Animation>
```

| `set` | Katalog | `variant` |
| --- | --- | --- |
| `"adw"` (bawaan) | Adwaita dan GNOME Icon Development Kit | `"symbolic"` (akhiran `-symbolic` opsional pada `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (bawaan), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (bawaan), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Atur satu dimensi (`width` atau `height`) untuk menskalakan secara proporsional, atau atur keduanya untuk memusatkan ikon di dalam kotak tersebut sambil mempertahankan rasio aspek. Anda juga dapat memanggil `Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
