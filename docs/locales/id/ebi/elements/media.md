# Gambar dan Video

Gunakan `<Image>` untuk menampilkan bitmap, SVG, [Tekstur](../graphics/textures.md) prosedural, atau [shader piksel 2D](../graphics/shaders.md#2d-pixel-shaders), dan `<Video>` untuk melapiskan klip video di dalam adegan. Keduanya mendukung pemotongan sudut membulat, mode `fit`, serta [`Effect` piksel GPU](../graphics/materials-and-effects.md#gpu-pixel-effects) per lapisan.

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
