# Box dan Tata Letak

```ebi-demo-open
fn tiles(): List<Element> {
    return [
        <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-purple3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-orange3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-green3/>,
    ]
}

let row_count = 4
let label_height = 15pt
let section_gap = 5pt

fn caption(label: String): Element {
    return <Text text-sm height={label_height} fill="light1">{label}</Text>
}

mut compression = 0
sig row_width = 100% - 42% * compression
sig row_height = 32pt - 6pt * compression
sig column_width = 100% - 18% * compression
sig column_height = row_count * row_height + (row_count - 1) * (label_height + 2 * section_gap)

<Box w-94% h-244 p-10 gap-12 flex-row items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Box w-70% shrink-0 flex-col gap={section_gap}>
        {caption("Fixed gap")}
        <Box width={row_width} height={row_height} p-6 flex-row gap-10 items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space between")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-between items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space around")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-around items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Row growth")}
        <Box width={row_width} height={row_height} p-6 gap-10 flex-row rounded-8 bg-dark3>
            <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>
            <Box basis-48 grow h-full rounded-5 bg-purple3/>
            <Box basis-52 flex_grow={2} h-full rounded-5 bg-orange3/>
            <Box w-26 h-full shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
    <Box grow flex-col gap={section_gap}>
        {caption("Column growth")}
        <Box width={column_width} height={column_height} p-6 gap-6 flex-col items-center rounded-8 bg-dark3>
            <Box w-26 h-18 shrink-0 rounded-5 bg-blue3/>
            <Box w-26 basis-60 grow rounded-5 bg-purple3/>
            <Box w-26 basis-60 flex_grow={2} rounded-5 bg-orange3/>
            <Box w-26 h-18 shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
</Box>

wait(450ms)
animate(compression, to=1, duration=1100ms, ease="smootherstep")
wait(450ms)
animate(compression, to=0, duration=1100ms, ease="smootherstep")
```

Saat ukuran kotak berubah, `gap-10` menjaga jarak antarubin pada baris pertama tetap 10 poin.
`justify-between` menempatkan ruang yang tersedia di antara ubin. Dengan
`justify-around`, celah bagian luar memiliki lebar setengah dari celah antarubin.

Pada contoh pertumbuhan, ubin biru dan hijau mempertahankan ukuran sumbu utamanya dengan
`shrink-0`. Ubin ungu dan oranye memulai dari ukuran `basis-*` masing-masing dan
menyusut ketika ruang habis. Ketika ada ruang untuk tumbuh, oranye mengambil ruang ekstra
dua kali lebih banyak daripada ungu. Hal ini mengubah lebar pada baris dan tinggi pada kolom.

Gunakan [Animasi](../animation.md) untuk mengatur tata letak saat aksi diputar. Celah dan padding-nya menggunakan durasi.

## Mengatur posisi anak

Sebuah `Box` bersifat transparan secara bawaan dan menumpuk elemen anaknya secara vertikal. `Box` polos mengisi lebar yang tersedia dan mengambil tingginya dari anak-anaknya. Gunakan `flex-row` untuk alur horizontal atau `flex-col` untuk alur fleksibel vertikal. Kotak fleksibel tanpa lebar akan menyesuaikan isinya dalam lebar yang tersedia. Tambahkan `w-full` untuk mengisi ruang tersebut.

| Atribut yang berguna | Efek |
| --- | --- |
| `gap-8`, `p-16` | Menambahkan jarak di antara anak atau di sekeliling konten. |
| `items-start`, `items-center`, `items-end` | Menyelaraskan anak melintang terhadap arah alur. |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Mendistribusikan anak di sepanjang arah alur. |
| `grow`, `shrink`, `basis-80` | Mengontrol cara anak memanfaatkan ruang yang tersedia. |
| `flex-wrap` | Memulai baris atau kolom baru ketika ruang untuk anak habis. |

## Mengatur ukuran dan menempatkan elemen

```ebi-demo-open
fn tile(width: Length, color: Color): Element {
    return <Box width={width} h-26 shrink-0 rounded-5 fill={color}/>
}

mut wrap_width = 100%

<Box w-94% p-12 gap-7 flex-col items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Text text-sm fill="light1">Fixed, growing, and percentage widths</Text>
    <Box w-full h-42 p-6 gap-6 flex-row rounded-8 bg-dark3>
        <Box w-66 h-full shrink-0 rounded-5 bg-blue4 flex-row items-center justify-center>
            <Text text-sm fill="light1">66pt</Text>
        </Box>
        <Box basis-48 grow h-full rounded-5 bg-purple4 flex-row items-center justify-center>
            <Text text-sm fill="light1">Grow</Text>
        </Box>
        <Box w-28% h-full rounded-5 bg-green5 flex-row items-center justify-center>
            <Text text-sm fill="light1">28%</Text>
        </Box>
    </Box>
    <Text text-sm fill="light1">Wrapping fixed-width tiles</Text>
    <Box width={wrap_width} p-6 gap-6 flex-row flex-wrap rounded-8 bg-dark3>
        {tile(50pt, Color("blue3"))}
        {tile(66pt, Color("purple3"))}
        {tile(42pt, Color("orange3"))}
        {tile(58pt, Color("green3"))}
        {tile(46pt, Color("red3"))}
        {tile(62pt, Color("yellow3"))}
    </Box>
</Box>

wait(600ms)
animate(wrap_width, to=55%, duration=900ms, ease="smootherstep")
wait(600ms)
animate(wrap_width, to=100%, duration=900ms, ease="smootherstep")
```

Ubin pertama mempertahankan lebar 66 poin. Ubin kedua memulai dari basis 48 poin dan tumbuh mengisi ruang tersisa. Ubin ketiga dimulai pada 28% dari lebar konten baris. Pada baris kedua, `flex-wrap` memindahkan ubin ke baris baru saat wadah menyempit.

Gunakan `w-240` atau `h-100` untuk menetapkan ukuran dalam satuan poin. Seperti Tailwind, `w-full` adalah singkatan untuk `width={100%}`. Atribut ini menggunakan lebar konten induk setelah padding, atau lebar kanvas untuk elemen tingkat atas. Dalam baris fleksibel, elemen ini dapat menyusut untuk berbagi ruang dengan elemen saudaranya. Gunakan `shrink-0` jika item harus mempertahankan lebar penuhnya.

Gunakan `width={60%}` untuk persentase lain atau `h-full` untuk mengisi tinggi induk yang telah ditetapkan. Atribut eksplisit menimpa utilitas.

Gunakan `x_align={Align.Center}` atau `y_align={Align.End}` untuk menyelaraskan elemen itu sendiri. `position={[x, y]}` menggeser posisinya. Elemen anak dengan `absolute` dapat melapisi elemen saudaranya tanpa mengambil ruang dalam alur. Untuk kotak yang terpotong dan dapat digulir, lihat [Menggulir](#scrolling).

## Material permukaan

Sebuah `Box` menerima `material` bersama dengan atribut tata letaknya yang biasa.
`corner_style="continuous"` memperhalus transisi dari setiap sisi lurus
ke bagian sudut.

```ebi-demo-open
fn<sig> sheen(ctx: ShaderContext, sig sweep: Number, shade: Color, shine: Color): Color {
    let light = max(0, 1 - 4 * abs(ctx.u - 0.45 * ctx.v - sweep))
    return Rgb(
        lerp(shade.to_rgb().red, shine.to_rgb().red, light),
        lerp(shade.to_rgb().green, shine.to_rgb().green, light),
        lerp(shade.to_rgb().blue, shine.to_rgb().blue, light),
    )
}

mut progress = 0.12
sig sweep = -0.42 + 1.46 * progress
let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("yellow1").alpha(24%))
let press_example = <Box w-full h-108 rounded-18 corner_style="continuous" fill="purple5"/>
let highlight = sheen(sweep = sweep, shade = Color("dark4"), shine = Color("blue1"))

<Box w-full h-full p-14 gap-10 flex-row items-center fill="dark4">
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Glass</Text>
        <Box w-full h-108 rounded-14 flex-row items-center justify-center fill="dark3" overflow="hidden">
            <Box absolute w-full h-full p-6 gap-5 flex-row>
                <Box flex-1 h-full rounded-3 fill="orange1"/>
                <Box flex-1 h-full rounded-3 fill="blue2"/>
                <Box flex-1 h-full rounded-3 fill="green1"/>
                <Box flex-1 h-full rounded-3 fill="purple2"/>
                <Box flex-1 h-full rounded-3 fill="yellow1"/>
            </Box>
            <Box w-76% h-66% rounded-18 corner_style="continuous" material={glass}/>
        </Box>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Press ripple</Text>
        {press_example}
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader = highlight)}/>
    </Box>
</Box>

<Animation flow="parallel">
    {press_example.ripple(tint = Color("purple1").alpha(85%), origin = [0.27, 0.58], grain = 0.65)}
    {animate(progress, to = 1, duration = 1.8s, ease = "linear")}
</Animation>
wait(350ms)
```

- `Material.glass` mengambil sampel gambar sebelumnya pada lapisan yang sama. Material ini membiaskan
  dan memburamkan latar belakang. Tepian yang terang dan bevel yang lebih gelap merespons
  kecerahan latar belakang yang diberi warna. Atur `blur` ke simpangan baku
  Gaussian dalam poin, dan `refraction` ke pembelokan maksimum dalam poin.
  Ubah alfa pewarnaan untuk menyesuaikan kekuatannya.
- `Material.shader` menjalankan fungsi GPU secara langsung pada permukaan kotak.
  Argumen `sig` yang terikat memperbarui shader seiring perubahan sinyal.
  Lihat [Fungsi GPU](../functions.md#gpu-functions) untuk bidang `ShaderContext`.

### Kertas

`Material.paper` menampilkan serat halus dan derau gradien samar pada lembaran
yang halus. Atur `color` untuk nada dasar lembaran, `grain` dari 0 hingga 1 untuk
kekuatan tekstur, dan `scale` dari 0.01 hingga 100 untuk mengatur ukuran tekstur.
Hasil akhirnya bergerak dan berputar mengikuti kotaknya.

Atur `seed` ke bilangan bulat untuk pola yang dapat diulang. Seed pecahan
memadukan pola-pola yang berdekatan. Kertas biru di bawah menganimasikan `seed` dari 0
ke 2 lalu kembali lagi.

```ebi-demo-open
let white = Material.paper()
let blue = Color("blue1")
mut seed = 0
sig blue_paper = Material.paper(color = blue, seed = seed)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Paper</Text>
        <Box w-full h-144 rounded-4 material={white}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Blue paper</Text>
        <Box w-full h-144 rounded-4 material={blue_paper}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-144 rounded-4 material={Material.eggshell(color = blue)}/>
    </Box>
</Box>

animate(seed, to = 2, duration = 3s, ease = "linear")
animate(seed, to = 0, duration = 3s, ease = "linear")
```

### Kulit telur

`Material.eggshell` memberikan permukaan dengan tekstur berbintik halus serta variasi nada
lembut di balik butirannya. Contoh warna di sebelah kanan menggunakan warna biru yang sama dengan
kertas di sampingnya. Kulit telur menerima kontrol `color`, `grain`, dan `scale` yang sama.

### Marmer

`Material.marble` menggambar batu berurat lembut. `color` dan `vein` secara bawaan menggunakan
`light1` dan `light5` dari Adwaita. `contrast` mengatur kekuatan urat dari 0 hingga 1 dengan
nilai bawaan 0.35. `scale` mengatur ukuran pola dari 0.01 hingga 100, di mana
nilai yang lebih besar menghasilkan jarak yang lebih lebar. Urat tetap menempel pada kotak saat kotak
bergerak atau berputar.

```ebi-demo-open
let cool = Material.marble(color = Color("blue1"), vein = Color("blue5"), contrast = 0.65)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-128 rounded-8 material={Material.marble()}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Blue marble</Text>
        <Box w-full h-128 rounded-8 material={cool}/>
    </Box>
</Box>
```

### Arsiran

`Material.hatches` menggambar berkas goresan tinta halus yang saling tumpang tindih di atas
isian kotak. Nilai bawaan menempatkan 50 goresan per 100 poin, masing-masing selebar 0.45 poin,
dalam arah yang bervariasi di sekitar `45deg`. Ubah `density` untuk menyesuaikan
jarak, `width` untuk menyesuaikan ketebalan, dan `length` untuk menskalakan
berkas goresan. `roughness` memvariasikan arah goresan dari 0 hingga 1. Atur
`crosshatch = false` untuk satu set arah saja.

```ebi-demo-open
let ink = Color("dark4").alpha(72%)
<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-128 rounded-8 fill="light2" material={Material.hatches(color = ink)}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">One main angle</Text>
        <Box w-full h-128 rounded-8 fill="light2"
            material={Material.hatches(color = ink, crosshatch = false)}/>
    </Box>
</Box>
```

## Efek riak

`box.ripple()` memutar gelombang tekan sementara di atas kotak. Gelombang dimulai pada
`origin`, yang secara bawaan berada di tengah. Gunakan `[0, 0]` untuk kiri atas
atau `[1, 1]` untuk kanan bawah. Atur `tint` untuk mengubah warna dan
`grain=0` untuk menghilangkan kilau tepi.

Durasi bawaannya berlangsung selama `825ms` dengan tekanan `fast_out_slow_in` dari Android
dan pelepasan linear. Atur `duration` untuk menskalakan kedua fase, atau berikan
`ease` untuk mengontrol gelombang di seluruh efek. Pelonggaran dapat berupa
nama seperti `"linear"` atau [Kurva](../types/curves.md) skalar yang memetakan
waktu ternormalisasi ke progres gelombang dari 0 hingga 1.

## Menggulir

Atur `overflow` (atau `overflow_x` dan `overflow_y`) pada sebuah `Box` untuk memotong anak
dan menganimasikan posisi gulir:

- `"auto"` — tampilkan bilah gulir saat konten meluap
- `"scroll"` — selalu tampilkan bilah gulir
- `"hidden"` — potong konten dan gulir secara terprogram
- `"visible"` — izinkan anak melampaui batas kotak (kedua sumbu harus `"visible"`)

```ebi-demo-open
fn Row(label: String, color: String): Element {
    return <Box shrink-0 p-12 rounded-lg fill={Color(color)}>
        <Text text-lg>{label}</Text>
    </Box>
}

let viewport = <Box w-54% h-52% flex-col p-10 gap-8 rounded-xl bg-card_bg_dark
    overflow-y-auto x_align={Align.Center} y_align={Align.Center}>
    {Row("01 · Start", "blue4")}
    {Row("02 · Keep going", "purple4")}
    {Row("03 · Almost there", "green5")}
    {Row("04 · End", "orange5")}
</Box>
viewport
wait(400ms)
viewport.scroll_to(y=100%, duration=1.3s, ease="smootherstep")
wait(400ms)
viewport.scroll_to(y=0%, duration=1.3s, ease="smootherstep")
```

```ebi-signature
view.scroll_to(
    to?: List<Length, 2> | List<Percent, 2>,
    x?: Length | Percent, y?: Length | Percent,
    line?: Number, range?: CodeRange,
    align: "nearest" | "start" | "center" | "end" = "nearest",
    duration: Duration = 300ms, ease: Easing = "spring"
): Animation
```

Gunakan `to` untuk kedua sumbu, `x` atau `y` untuk satu sumbu, atau `line` / `range` dengan
[Code](../code.md) (nomor baris dimulai dari 1). Atur `scroll={offset}` pada
beberapa tampilan dan animasikan `offset` dengan `animate(...)` untuk menggulirnya secara serentak.
