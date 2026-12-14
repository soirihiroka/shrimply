# Memulai Cepat

Ebi (**Expression-based Interpreter**) adalah bahasa Shrimply untuk grafik
gerak prosedural dan ekspresi properti.

```ebi-demo-open
let remote_fonts = reflect(false, label="Remote font")
let sans = remote_fonts ? Font(["Noto Sans JP", "sans-serif"]) : Font(["sans-serif"])
let greeting = reflect("Hello World")
let title = <Text font={sans} font_size={72pt} font_weight={650} fill="light1">{greeting}</Text>

let seed = 51

fn launch_position(rng: Random): List<Percent, 2> {
    let side = rng.choose(0, [-1, 1])
    let x = rng.integer(1, min = 30, max = 55) * 1%
    let offscreen_y = 120%
    return [side * x, offscreen_y]
}

let blue_rng = Random(seed)
let orange_rng = Random(seed + 1)
let paper_rng = Random(seed + 2)
let green_rng = Random(seed + 3)
let eggshell_rng = Random(seed + 4)
let blue_start = launch_position(blue_rng)
let orange_start = launch_position(orange_rng)
let paper_start = launch_position(paper_rng)
let green_start = launch_position(green_rng)
let eggshell_start = launch_position(eggshell_rng)

let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("blue1").alpha(32%))
let paper = Material.paper(color = Color("light2"), grain = 0.7)
let eggshell = Material.eggshell(color = Color("purple1"))
let marble = Material.marble(color = Color("green1"), vein = Color("green5"), contrast = 0.65, scale = 0.7)
let hatches = Material.hatches(color = Color("orange5").alpha(80%))
let rest_radius = 40pt
mut tonal_radius = rest_radius
let blue = <Box position={blue_start} w-126 h-126 rounded-32 corner_style="continuous" material={glass}
    x_align={Align.Center} y_align={Align.Center}/>
let orange = <Box position={orange_start} w-150 h-84 radius={tonal_radius}
    fill="orange1" material={hatches} rotation={-24deg} x_align={Align.Center} y_align={Align.Center}/>
let sheet = <Box position={paper_start} w-114 h-66 rounded-2 material={paper}
    rotation={24deg} x_align={Align.Center} y_align={Align.Center}/>
let green = <Box position={green_start} w-96 h-96 rounded-full material={marble}
    x_align={Align.Center} y_align={Align.Center}/>
let painted = <Box position={eggshell_start} w-92 h-68 rounded-10 material={eggshell}
    x_align={Align.Center} y_align={Align.Center}/>

let shapes = [painted, orange, sheet, green]
shapes.fade_out(duration = 0s)
# Draw the lens above the shapes and keep the title above the lens.
blue.fade_out(duration = 0s)

title.write(duration = 800ms)
wait(550ms)
title.edit("Hello Ebi!", animation = "type", duration = 550ms)

wait(100ms)
if remote_fonts {
    let fonts = [
        Font(["Lobster", "sans-serif"]),
        Font(["Playfair Display", "serif"]),
        Font(["Bricolage Grotesque", "sans-serif"]),
        Font(["Rubik", "sans-serif"])
    ]
    for font in fonts {
        title.edit(font = font)
        wait(100ms)
    }
    title.edit(font = sans)
} else {
    wait(400ms)
}
wait(80ms)

let longest_flight = 880ms
let stagger = 80ms

fn toss(shape: Element, start: List<Percent, 2>, rng: Random, delay: Duration): Animation {
    let flight = rng.integer(3, min = 720, max = longest_flight / 1ms) * 1ms
    let end_x = -start[0] * rng.integer(4, min = 7, max = 11) / 10
    let apex = rng.number(5, min = -32%, max = -15%)
    let turn = rng.number(6, min = -100deg, max = 100deg)
    # Short time handles leave more of the flight near the apex.
    let distance = end_x - start[0]
    let handle_time = flight / 16
    let lift = (apex - start[1]) * 4 / 3
    let path = Curve(keys = [
        Keyframe(time = 0s, value = start, tangents = "manual",
            handle_out = {
                time = handle_time,
                value = [distance / 4, lift]
            }),
        Keyframe(time = flight, value = [end_x, start[1]], tangents = "manual",
            handle_in = {
                time = -handle_time,
                value = [-distance / 8, lift]
            })
    ])
    return <Animation offset={delay}>
        {shape.fade_in(duration = 0s)}
        {shape.move_to(path)}
        {shape.rotate_to(turn, duration = flight, ease = "linear")}
        <Animation offset={flight}>
            {shape.fade_out(duration = 0s)}
        </Animation>
    </Animation>
}

<Animation duration={longest_flight + 3 * stagger}>
    {toss(painted, eggshell_start, eggshell_rng, 0ms)}
    {toss(orange, orange_start, orange_rng, stagger)}
    {toss(sheet, paper_start, paper_rng, 2 * stagger)}
    {toss(green, green_start, green_rng, 3 * stagger)}
    {toss(blue, blue_start, blue_rng, 2 * stagger)}
    <Animation offset={stagger} flow="sequence">
        {animate(tonal_radius, to = 12pt, duration = 230ms)}
        {animate(tonal_radius, to = rest_radius, duration = 430ms)}
    </Animation>
</Animation>
wait(290ms)
title.uncreate(duration = 700ms)
wait(200ms)
```

## Coba di playground

- Gunakan kontrol **Greeting** untuk mengubah teks pembuka, atau sunting
  string pengganti pada `title.edit("Hello Ebi!", ...)`.
- Alihkan **Remote font** untuk mengunduh dan berganti-ganti font web pada
  judul.
- Ubah `seed` untuk menghasilkan himpunan arah peluncuran, busur,
  dan putaran berulang yang berbeda.
- Sesuaikan alfa pada `Color("blue1").alpha(32%)` di `glass` untuk mengubah seberapa
  kuat lensa biru mewarnai bentuk-bentuk yang melintas di belakangnya.

## Apa yang digunakan adegan ini

- **Input terefleksi dan variabel beranimasi:** `reflect(...)` mengekspos
  **Remote font** (dengan `label` eksplisit) dan **Greeting** (diberi label
  secara otomatis dari nama variabel `greeting`) ke playground dan
  inspektor Shrimply, sementara `mut tonal_radius` menggerakkan radius sudut
  bentuk oranye di tengah lintasan. Lihat [Variabel](variables.md).
- **Keacakan deterministik:** `Random(seed)` menghasilkan posisi, durasi,
  dan rotasi yang dapat diulang di setiap render. Lihat [Nilai acak](types.md#random-values).
- **Elemen dan material permukaan:** Elemen `<Text>` dan `<Box>` menggabungkan
  sintaks tag XML dengan `Material.glass`, `Material.hatches`, `Material.paper`,
  `Material.eggshell`, dan `Material.marble`. Lihat
  [Material permukaan](elements/box.md#surface-materials).
- **Kurva dan komposisi linimasa:** `toss(...)` membangun `Curve`
  tangen-manual dari `Keyframe` dan mengembalikan grup `<Animation>` yang dapat digunakan ulang,
  disusun bertahap secara paralel dalam jendela waktu tetap. Lihat [Kurva](types/curves.md) dan
  [Animasi](animation.md).

## Gunakan di Shrimply

Simpan skrip sebagai `hello.ebi` lalu seret ke trek video. Menyimpan berkas
akan memuat ulang klip secara otomatis, dan input yang terefleksi muncul di inspektor.
Untuk memeriksa atau merender adegan dari terminal, lihat [Ebi CLI](cli.md).

## Langkah selanjutnya

1. [Sintaks](syntax.md) — pernyataan, kondisional, `match`, perulangan, modul, dan pemanggilan tag XML.
2. [Variabel](variables.md) — input `let`, `mut`, `sig`, dan `reflect(...)`.
3. [Fungsi](functions.md) — kapabilitas, aplikasi parsial, klausa berpenjaga, dan fungsi GPU.
4. [Tipe Data](types.md) — satuan, koleksi, DataFrame, SQL, warna, kurva, dan tekstur.
5. [Elemen](elements.md) dan [Animasi](animation.md) — tata letak, media, bagan, adegan 3D, dan komposisi linimasa.
