# Fungsi

Berikan fungsi parameter bertipe dan tipe kembalian, lalu panggil berdasarkan nama atau
dengan [sintaks tag XML](syntax.md#xml-tag-syntax).

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

Fungsi generik mendukung nilai bawaan parameter tipe (`<T = Data>`) dan
batasan (`<T: Numeric>`). Berikan argumen tipe sesuai urutan deklarasi
atau sebutkan namanya, seperti pada `choose<Right = String>(...)`. Argumen posisional
mendahului argumen bernama. Argumen tipe yang tidak Anda sertakan tetap dapat diinferensikan atau menggunakan
nilai bawaan yang dideklarasikan. Alias tipe generik juga menerima argumen bernama.

## Fungsi murni dan kapabilitas

Fungsi bersifat murni secara bawaan: fungsi dapat membaca argumennya, nilai `let`
luar yang tidak dapat diubah, serta fungsi pembantu murni, dan fungsi dapat mengubah variabel sementara lokal.
Membaca atau menulis status luar, menerima sinyal langsung, atau melakukan pembacaan
eksternal memerlukan kapabilitas eksplisit pada deklarasi:

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` mengizinkan parameter yang dapat diubah dan penulisan yang dapat diamati.
- `sig` mengizinkan parameter sinyal langsung dan nilai kembalian sinyal.
- `ref` mengizinkan pembacaan status luar yang dapat diubah/sinyal atau sumber daya eksternal.

Kapabilitas merupakan bagian dari tipe fungsi (seperti `fn (value: Number): Number`
atau `fn<ref> (): Number`), dan pemanggil harus mengizinkan setiap kapabilitas yang dibutuhkan oleh
fungsi yang dipanggilnya. Boolean `assert(condition, message=...)` dan kueri data baca-saja
bersifat murni.

## Parameter dan nilai kembalian sinyal

Parameter biasa mengambil sampel nilai saat ini pada waktu pemanggilan. Tandai parameter
dan tipe kembalian dengan `sig` (dan berikan fungsi kapabilitas `<sig>`) agar
nilai tetap langsung:

```ebi
fn<sig> twice(sig value: Number): sig Number {
    return value * 2
}

mut count = 1
sig doubled = twice(count)
let saved = doubled
count = 2
assert(doubled == 4)
assert(saved == 2)
```

Parameter `sig` juga menerima konstanta. Tulis `: sig List<Number>` untuk mengembalikan
daftar langsung.

## Fungsi anonim

Fungsi anonim menggunakan sintaks parameter bertipe dan nilai kembalian yang sama serta menangkap
ikatan leksikal:

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## Aplikasi parsial

Berikan satu atau lebih argumen bernama ke fungsi berklausa tunggal sambil membiarkan
setidaknya satu argumen wajib tetap terbuka untuk membuat fungsi baru bagi parameter
yang tersisa. Ebi langsung memeriksa tipe argumen yang diikat. Setelah semua argumen
wajib terpenuhi, Ebi memanggil fungsi tersebut dan mengisi parameter opsional yang
tidak disertakan dengan nilai bawaannya.

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

Argumen terikat biasa diambil sampelnya saat fungsi parsial dibuat,
sedangkan parameter `sig` yang diikat tetap langsung. Fungsi parsial dapat diteruskan sebagai
argumen, dikembalikan, disimpan dalam rekaman atau daftar, atau diteruskan ke
[fungsi GPU](#gpu-functions).

## Klausa fungsi berpenjaga

Sebuah fungsi dapat mendeklarasikan beberapa klausa disjoin yang dipilih berdasarkan literal string atau
penyempitan numerik:

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int` adalah penyempitan bilangan bulat dari `Number`. Perbandingan memerlukan satuan yang cocok
(seperti `Duration <= 1s`). Domain klausa harus dapat dibuktikan disjoin—klausa yang tumpang tindih
merupakan kesalahan kompilasi alih-alih diselesaikan berdasarkan urutan sumber.

## Dokumentasi fungsi

Letakkan baris komentar `#` atau `##` yang berurutan tepat di atas deklarasi fungsi
untuk mendokumentasikannya. Server bahasa merender ringkasan Markdown pada fitur hover,
pelengkapan otomatis, dan bantuan tanda tangan. Gunakan `@param` untuk parameter, `@returns` untuk
hasil, dan `@example` untuk contoh:

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

Tulis komentar dokumen terpisah di atas klausa overload untuk mendeskripsikan masing-masing klausa.

## Fungsi GPU

Fungsi Ebi yang menerima `ctx: ShaderContext` dan mengembalikan `Color` dapat dijalankan
di GPU per teksel melalui `ShaderTexture` atau `Material.shader`. Gunakan
[aplikasi parsial](#partial-application) untuk mengikat uniform dan parameter `sig`
langsung berdasarkan nama:

```ebi-demo-open
fn<sig> rings(ctx: ShaderContext, sig phase: Number, shadow: Color, tint: Color): Color {
    let x = ctx.aspect * (2 * ctx.u - 1) - 0.26 * cos(phase)
    let y = 2 * ctx.v - 1 - 0.26 * sin(phase)
    let distance = hypot(x, y)
    let wave = 0.5 + 0.5 * cos(20 * distance - 3 * phase)
    let glow = wave * wave / (1 + 1.15 * distance * distance)
    return Rgb(
        lerp(shadow.to_rgb().red, tint.to_rgb().red, glow),
        lerp(shadow.to_rgb().green, tint.to_rgb().green, glow),
        lerp(shadow.to_rgb().blue, tint.to_rgb().blue, glow),
    )
}

fn<sig> plasma(ctx: ShaderContext, sig phase: Number): Color {
    let x = ctx.aspect * (2 * ctx.u - 1)
    let y = 2 * ctx.v - 1
    let flow_x = x + 0.38 * sin(2 * y + 0.95 * cos(3 * x + phase))
    let flow_y = y + 0.33 * cos(2.4 * x - 0.95 * sin(3 * y - phase))
    let current = sin(3.8 * flow_x + 2.6 * flow_y + 1.4 * sin(2.7 * flow_y - phase))
    let shear = cos(1.7 * flow_x - 4.6 * flow_y + 1.2 * sin(2.1 * flow_x + phase))
    let seam = sin(4.5 * flow_y + 2.4 * flow_x + 1.6 * current)
    let glow = 0.5 + 0.24 * current + 0.18 * shear + 0.08 * seam
    let rim = 1 - abs(seam)
    let hue = TAU * (0.56 + 0.89 * glow - 0.21 * shear)
    let highlight = glow * glow * (0.6 * glow + 0.18 * rim * rim)
    let chroma = 0.5 * glow * (1 - highlight)
    return Rgb(
        highlight + chroma * (1 + cos(hue)),
        highlight + chroma * (1 + cos(hue - TAU / 3)),
        highlight + chroma * (1 + cos(hue + TAU / 3)),
    )
}

mut progress = 0
sig phase = TAU * progress
let ripple_shader = rings(phase = phase, shadow = Color("dark4"), tint = Color("blue1"))
let plasma_shader = plasma(phase = phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = plasma_shader)}/>
    </Box>
</Box>
animate(progress, to = 1, duration = 6s, ease = "linear")
```

### `ShaderContext` dan subset yang didukung

- `ctx.u`, `ctx.v`, dan `ctx.uv` memberikan koordinat ternormalisasi dari kiri atas.
- `ctx.resolution` memberikan ukuran tekstur dalam piksel, `ctx.aspect` adalah lebar
  dibagi tinggi, dan `ctx.dpi` memberikan DPI viewport.
- Argumen yang diikat tetap diperiksa tipenya; parameter `sig` yang diikat diambil sampelnya setiap
  frame dan memperbarui tekstur GPU secara otomatis.
- Abaikan `size` pada `ShaderTexture` agar cocok dengan dimensi piksel frame `Image`,
  atau berikan `size` untuk [Tekstur](types/textures.md) beresolusi tetap.
- Tipe input terikat yang didukung: `Number` tanpa satuan, `Bool`, `Color`, dan
  daftar numerik berukuran tetap.
- Konstruk isi yang didukung: aritmetika, perbandingan, `let`, `if`, `return`,
  pengindeksan daftar konstan, `Rgb`, literal `Color`, pembacaan kanal RGB, fungsi
  matematika yang didukung, dan pemanggilan langsung ke pembantu murni. Evaluasi GPU menggunakan float
  32-bit; kembalikan kanal warna terbatas yang ternormalisasi.

### Matematika di CPU dan GPU

Kode Ebi biasa dan shader tekstur, material, verteks, serta fragmen berbagi
operasi skalar dan vektor. Operasi skalar meliputi `fract`, `lerp`,
`smoothstep`, `clamp`, dan trigonometri. Operasi vektor meliputi `dot`,
`norm`, `normalize`, dan `cross`. Gunakan daftar berpanjang tetap dua hingga empat
angka untuk vektor shader dan tiga angka untuk `cross`. Menormalisasi vektor nol
mengembalikan nol.

Kedua fungsi noise gradien menerima `List<Number, 2>` berelemen dua dan mengembalikan
`[value, dx, dy]`, dengan `dx` dan `dy` adalah turunan parsial analitik
terhadap koordinat input. Gunakan keduanya dalam kode Ebi biasa serta dalam shader
verteks dan fragmen mesh.

| Fungsi | Kisi dan interpolasi |
| --- | --- |
| `perlin_noise([x, y])` | Noise Perlin yang disempurnakan dengan interpolasi kuintik pada kisi persegi. |
| `simplex_noise([x, y])` | Noise gradien simplex dengan peluruhan radial pada kisi segitiga. |

### Ekspor WGSL

`shader_wgsl(shader = ripple_shader)` mengembalikan sumber komputasi WGSL yang dihasilkan
tanpa menjalankan pass GPU. Host WebGPU mengikat tekstur penyimpanan RGBA8 pada
grup 0 pengikatan 0 dan melakukan dispatch dalam grup kerja 8×8. Pengikatan 1 adalah
buffer float 32-bit terkemas baca-saja yang dimulai dengan DPI diikuti oleh argumen yang diikat pada
offset yang disebutkan dalam sumber yang dihasilkan (`Bool` menggunakan 0/1; `Color` menggunakan
kanal sRGBA lurus).
