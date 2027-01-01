# Gambar dan Video

Gunakan `<Image>` untuk menampilkan bitmap, SVG, [Tekstur](../graphics/textures.md) prosedural, atau [shader piksel 2D](../graphics/shaders.md#2d-pixel-shaders), `<Video>` untuk melapiskan klip video di dalam adegan, dan `<QrCode>` untuk merender kode QR ISO/IEC 18004 yang dapat dipindai. Ketiganya mendukung pemotongan sudut membulat, mode `fit`, serta [`Effect` piksel GPU](../graphics/materials-and-effects.md#gpu-pixel-effects) per lapisan.

```ebi-demo-open
let flowers = "https://cdn.jsdelivr.net/gh/mdn/shared-assets@bce59dcddb61940e27bb690b1298b1b311a4a7cf/videos/flower.mp4"
let insect = "https://upload.wikimedia.org/wikipedia/commons/0/04/Bumblebee_on_flowers.webm"
let speed: Number<0.25, 3, 0.05> = reflect(1, label="Playback speed")
mut intro = 0.0
mut split = 0.0
mut expand = 0.0
mut outro = 0.0

fn monochrome(amount: Number, red: Number, green: Number, blue: Number): List<Effect> {
    let luma = [0.2126, 0.7152, 0.0722] * amount
    let color = 1.0 - amount
    return amount == 0.0 ? [] : [Effect.channel_mixer(red=[color, 0, 0] + red * luma,
        green=[0, color, 0] + green * luma, blue=[0, 0, color] + blue * luma)]
}

let left = <Video src={flowers} width={100% - 52% * split} height={100% - 18% * split}
    position={[-25% * split, 0%]} radius={18pt * split} opacity={intro * (1.0 - expand)}
    effects={monochrome(split, 0.98, 0.67, 0.36)} fit="cover" offset={500ms} rate={speed} loop={true}/>
let right = <Video src={insect} width={48% + 52% * expand} height={82% + 18% * expand}
    position={[(76% - 51% * split) * (1.0 - expand), 0%]} radius={18pt * (1.0 - expand)} opacity={1.0 - outro}
    effects={monochrome(1.0 - expand, 0.35, 0.85, 0.98)} fit="cover" rate={speed} loop={true}/>

left
animate(intro, to=1.0, duration=650ms, ease="smootherstep")
wait(450ms)
right
animate(split, to=1.0, duration=1.2s, ease="spring")
wait(900ms)
animate(expand, to=1.0, duration=1.3s, ease="spring")
wait(700ms)
animate(outro, to=1.0, duration=650ms, ease="smootherstep")
wait(300ms)
```

[Klip bunga dari MDN](https://github.com/mdn/shared-assets/tree/main/videos) dan [klip lebah oleh Роман Рябенко, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## Gambar

Berikan `Texture`, `ShaderTexture(...)`, jalur relatif terhadap berkas `.ebi`, atau URL HTTPS ke `src`. `<Image>` menerima semua [format bitmap yang didekode oleh `Texture`](../graphics/textures.md#creating-and-loading-textures) serta berkas dan URL SVG.

- Atur salah satu dari `width` atau `height` untuk mempertahankan rasio aspek, atau atur keduanya dengan `fit="cover"` untuk pemotongan terpusat.
- Pembulatan sudut (`radius`, `rounded-lg`, `rounded-full`) memotong tekstur, bitmap, dan SVG secara seragam.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

### Menganimasikan bagian dari SVG

Targetkan `id` elemen atau grup SVG yang dapat digambar (tanpa `#`) menggunakan `part="needle"` untuk merender subpohon tersebut saja, dan `exclude="needle"` untuk merender sisanya. Kedua lapisan mempertahankan viewBox SVG, transformasi leluhur, masker, dan klip, serta berputar mengelilingi pusat bingkai gambar (seperti pada [SVG dial ini](../../img/ebi-dial.svg)):

```ebi-demo-open
let dial = "https://raw.githubusercontent.com/soirihiroka/shrimply/main/docs/source/img/ebi-dial.svg"
let hand = <Image src={dial} part="needle" width={180pt} rotation={-125deg}
    x_align={Align.Center} y_align={Align.Center}/>
<Image src={dial} exclude="needle" width={180pt} x_align={Align.Center} y_align={Align.Center}/>
hand.rotate_to(95deg, duration=1.6s, ease="smootherstep")
hand.rotate_to(35deg, duration=900ms)
wait(400ms)
hand.rotate_to(-125deg, duration=900ms, ease="smootherstep")
```

Setiap `<Image>` memilih paling banyak satu `id` unik di pohon gambar utama (ID di dalam `<defs>` atau ID yang hilang/duplikat akan gagal saat tahap persiapan).

## Video

Lapisan `<Video>` mulai diputar saat dipasang pada lini masa:

- `offset` memilih stempel waktu awal di media sumber.
- `rate` mengatur skala kecepatan pemutaran (`1` adalah kecepatan normal, `0.5` adalah setengah kecepatan).
- `loop=true` mengulang secara terus-menerus; jika `false`, bingkai terakhir akan ditahan.
- `<Video>` hanya merender bingkai visual; tempatkan audio latar pada trek audio di Shrimply.
- Klip jarak jauh di peramban memerlukan URL HTTPS yang dapat dicari (seekable) dengan CORS diaktifkan dan `Content-Range` terekspos.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

**Inochi2D**

Letakkan file `.inp` atau `.inx` lokal di sebelah file Ebi. Gunakan nama parameter dan node fisika yang persis dari rig Anda. Contoh berikut memutar kepala, melepaskan semua penggerak fisika, lalu memulainya kembali.

```ebi
let avatar = <Inochi2D src="Aka.inx" width={480pt} height={480pt}
    keys={[
        {at: 0s, name: "Head:: Yaw-Pitch", x: -0.7, y: 0},
        {at: 1s, name: "Head:: Yaw-Pitch", x: 0.7, y: 0}
    ]}
    switches={[
        {at: 800ms, node: "*", enabled: false},
        {at: 1500ms, node: "*", enabled: true}
    ]} />
Animation(children=[avatar])
wait(2s)
```

Waktu mengikuti jam pemutaran elemen. Nilai menggunakan rentang parameter rig. Atur `y` ke nol untuk parameter satu dimensi. Setiap track melakukan interpolasi secara linier dari defaultnya dan menahan key terakhirnya. Fisika dimulai dalam keadaan aktif kecuali Anda mengatur `physics={false}`. Ganti `*` dengan nama penggerak untuk mengontrol penggerak tersebut saja. Sakelar terakhir yang berlaku yang menang. Saat dinonaktifkan, penggerak membiarkan parameter targetnya tersedia untuk animasi langsung.

Renderer mendukung tekstur PNG dan TGA, bagian, komposit, grup mesh, dan fisika pendulum sederhana. Ini menggambar ulang mesh yang berubah bentuk pada ukuran output. Animasi model tersemat dan tekstur BC7 tidak didukung.

## Kode QR

Gunakan `<QrCode>` untuk menempatkan kode QR ISO/IEC 18004 yang tajam dan dapat dipindai langsung di dalam adegan, atau [`Texture.qr_code`](../graphics/textures.md#creating-and-loading-textures) untuk menghasilkannya sebagai `Texture` guna keperluan komposisi, filter, atau material 3D.

```ebi-demo-open
mut hue = 220deg
sig accent = Oklch(0.32, 0.14, hue)
let qr = <QrCode data="https://shrimply.dev" ec="H" dark={accent} light="light1"
    width={148pt} rounded-lg x_align={Align.Center} y_align={Align.Center}/>

qr
animate(hue, to=340deg, duration=1.8s, ease="smootherstep")
animate(hue, to=220deg, duration=1.8s, ease="smootherstep")
```

```ebi-signature
QrCode(
    data: String,
    ec: "L" | "M" | "Q" | "H" = "M",
    quiet_zone: Number = 4,
    dark: Color = Color("#000000"),
    light: Color = Color("#ffffff"),
    module_size: Number = 1,
    version?: Number,
    mask?: Number,
    boost_ec: Bool = false,
    fit: "contain" | "fill" | "cover" = "contain"
): Element
```

| `ec` | Kapasitas pemulihan | Penggunaan umum |
| --- | --- | --- |
| `"L"` | ~7% | Simbol terkecil saat kontras cetak/layar bersih. |
| `"M"` | ~15% (bawaan) | Keseimbangan umum antara kepadatan dan ketahanan. |
| `"Q"` | ~25% | Toleransi lebih tinggi terhadap derau atau ukuran layar kecil. |
| `"H"` | ~30% | Redundansi maksimum, berguna saat menumpuk lencana atau logo di tengah. |

- `quiet_zone` mengatur lebar tepi terang dalam satuan modul (bawaan `4`, `0` untuk tanpa tepi).
- `dark` dan `light` menerima `Color` apa pun (atau singkatan string warna seperti `dark="blue5"` dan `light="transparent"` pada tag XML).
- `module_size` mengatur ukuran piksel setiap modul persegi (bawaan `1`, yang diskalakan dengan tajam menggunakan sampling nearest-neighbor).
- Kosongkan `version` (`1..40`) dan `mask` (`0..7`) untuk ukuran minimal otomatis dan pemilihan mask optimal; berikan `boost_ec=true` (atau cukup `boost_ec` pada tag) untuk meningkatkan koreksi galat secara otomatis selama masih muat dalam versi yang dipilih.
- `fit` secara bawaan bernilai `"contain"` agar modul tetap berbentuk persegi di dalam batas non-persegi.
- Semua opsi QR menerima sinyal reaktif dan berbagi cache `Texture.qr_code`.
