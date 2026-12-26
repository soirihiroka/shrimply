# Tekstur

`Texture` adalah buffer piksel 2D imutabel yang dapat Anda buat dari kode, muat dari jalur lokal atau URL, hasilkan dari kode QR, sintesis di GPU dengan [shader GPU](shaders.md#2d-pixel-shaders), proses secara reaktif menggunakan sinyal, dan tampilkan di dalam elemen [`Image`](../elements/media.md).

```ebi-demo-open
let tile = Texture(size=[2,2], pixels=[Color("blue5"), Color("orange3"), Color("orange3"), Color("blue5")])
let texture = tile.resize(size=[24,24], filter="nearest").tile(size=[72,72])
mut hue = 0deg
sig processed = texture.hue(hue)
<Image src={texture} width={124pt} position={[-90pt,0pt]}/>
<Image src={processed} width={124pt} position={[90pt,0pt]}/>
animate(hue, to=120deg, duration=1.6s, ease="smootherstep")
animate(hue, to=0deg, duration=1.6s, ease="smootherstep")
```


## Membuat dan memuat tekstur

```ebi-signature
read<Texture>(path: String): Texture
Texture(size: List<Number, 2>, pixels?: List<Color>, fill?: Color): Texture
Texture.qr_code(data: String, ec: "L" | "M" | "Q" | "H" = "M", quiet_zone: Number = 4, dark: Color = Color("#000000"), light: Color = Color("#ffffff"), module_size: Number = 1, version?: Number, mask?: Number, boost_ec: Bool = false): Texture
```

`read<Texture>` menerima jalur relatif terhadap berkas `.ebi` (seperti `"images/earth.jpg"`) atau URL HTTPS (di peramban, server harus mengizinkan CORS). Format bitmap yang didukung: PNG, JPEG, AVIF, WebP, HEIF/HEIC, JPEG XL, GIF, BMP, TIFF, ICO, Radiance HDR, OpenEXR, DDS, Netpbm (PBM, PGM, PPM, PAM), Farbfeld, dan TGA. Gambar animasi memuat frame bawaan atau frame pertamanya.

Berikan `pixels` dalam urutan row-major atau `fill` untuk warna solid (transparan secara bawaan).

```ebi
let photo = read<Texture>("images/earth.jpg")
<Image src={photo.grayscale()} width={170pt} height={170pt} fit="cover" rounded-lg/>
```

`Texture.qr_code` mengenkode teks UTF-8 menjadi `Texture` kode QR standar ISO/IEC 18004. Pilih `ec` (`"L"`, `"M"`, `"Q"`, atau `"H"`), modul tepi `quiet_zone` (bawaan `4`), warna `dark`/`light`, `version` (`1..40`) dan `mask` (`0..7`) tetap opsional, serta `boost_ec`. Pada `module_size=1` bawaan, setiap piksel adalah satu modul QR—sehingga `.size()` dan `.pixel([x, y])` membaca modul secara langsung dan `<Image>` / [`<QrCode>`](../elements/media.md#qr-code) menskalakannya dengan tajam. Naikkan `module_size` saat menumpuk lencana di tengah atau menerapkan filter piksel:

```ebi
let qr = Texture.qr_code(
    "https://shrimply.dev",
    ec="H",
    dark=Color("#111111"),
    light=Color("#ffffff"),
    module_size=8,
)
let [w, h] = qr.size()
let badge = Texture(size=[40, 40], fill=Color("blue3"))
<Image src={qr.composite(over=badge, at=[(w - 40) / 2, (h - 40) / 2])} width={160pt} rounded-lg/>
```

## Geometri dan filter

```ebi-signature
texture.size(): List<Number, 2>
texture.pixel(at: List<Number, 2>): Color
texture.sample(uv: List<Number, 2>, repeat_x: Bool = false): List<Number, 4>
texture.crop(min: List<Number, 2>, size: List<Number, 2>): Texture
texture.resize(size: List<Number, 2>, filter: "nearest" | "triangle" | "catmull-rom" | "gaussian" | "lanczos3" = "lanczos3"): Texture
texture.flip(axes: "x" | "y" | "xy" = "x"): Texture
texture.rotate(angle: Angle = 90deg, expand: Bool = true, filter: "nearest" | "triangle" = "triangle", fill: Color = Color("transparent")): Texture
texture.pad(size: List<Number, 2>, at?: List<Number, 2>, fill: Color = Color("transparent")): Texture
texture.tile(size: List<Number, 2>): Texture
texture.blur(radius: Number = 2): Texture
texture.sharpen(radius: Number = 2, amount: Number = 1, threshold: Number = 0): Texture
```

Koordinat dinyatakan dalam piksel. `crop` dan `pixel` memerlukan bilangan bulat nonnegatif, `pad` memusatkan posisi secara bawaan, rotasi searah jarum jam, dan pemfilteran memproses alfa dalam cahaya linear.

`sample` menggunakan koordinat ternormalisasi dengan `[0, 0]` di pojok kiri atas dan menginterpolasi secara bilinear RGBA linear straight-alpha. Gambar HDR dapat mengembalikan nilai RGB di atas 1. Setel `repeat_x=true` untuk membungkus melewati sambungan panorama. Koordinat vertikal dijepit ke tepi. Ikat tekstur sebagai parameter ke [shader fragmen mesh](shaders.md#3d-mesh-shaders) untuk mengambil sampelnya di GPU. Sebuah fungsi fragmen dapat menggunakan hingga empat tekstur berbeda.

Berikan sinyal untuk menganimasikan parameter filter seiring waktu:

```ebi
let pattern = tile.resize(size=[12,12], filter="nearest").tile(size=[72,72])
mut radius = 0
sig filtered = pattern.blur(radius=radius)
<Image src={filtered} width={162pt}/>
animate(radius, to=4, duration=1.4s, ease="smootherstep")
```

## Warna, mask, dan komposisi

```ebi-signature
texture.grayscale(): Texture
texture.invert(): Texture
texture.brightness(factor: Number = 1): Texture
texture.contrast(factor: Number = 1): Texture
texture.saturation(factor: Number = 1): Texture
texture.hue(angle: Angle): Texture
texture.blend(other: Texture, amount: Number = 0.5, space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab"): Texture
texture.composite(over: Texture, at: List<Number, 2> = [0, 0], mode: String = "normal", opacity: Number = 1): Texture
texture.mask(mask: Texture, channel: "alpha" | "luma" = "alpha"): Texture
texture.with_alpha(alpha: Number | Texture, channel: "alpha" | "luma" = "alpha"): Texture
texture.cutout(threshold: Number = 0.5): Texture
texture.draw(content: Element): Texture
```

- Faktor bernilai nonnegatif (`1` membiarkan kanal tidak berubah).
- `blend` memerlukan dimensi yang sama dan menggunakan ruang warna yang sama seperti [`Color.mix`](../graphics.md#mixing-colors).
- `mask` mengalikan alfa menggunakan tekstur mask berukuran sama (`channel="alpha"` atau `"luma"`), `with_alpha` menggantikan alfa, dan `cutout` menghasilkan alfa biner.
- `composite` menumpuk tekstur berukuran apa pun pada offset piksel bertanda dan memotongnya ke batas dasar.
- `draw` memanggang cuplikan `Element` 2D dengan perender WebGPU milik Ebi (gunakan bitmap atau bentuk Ebi alih-alih SVG, dan berikan `size` eksplisit ke `ShaderTexture`):

```ebi
let mask = Texture(size=[96,96]).draw(
    <Box w-54 h-54 rounded-full fill="white" x_align={Align.Center} y_align={Align.Center}/>
)
let accent = Texture(size=[24,24], fill=Color("orange3")).with_alpha(alpha=0.8)
let layered = pattern.mask(mask=mask).composite(over=accent, at=[56,56])
```

Semua metode `Texture` mengembalikan nilai imutabel dan menerima sinyal. Untuk menampilkan gambar, SVG, video, elemen `<QrCode>`, dan `Effect` GPU per lapisan, lihat [Gambar dan Video](../elements/media.md).
