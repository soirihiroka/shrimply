# Gambar dan Video

Gunakan `<Image>` untuk menampilkan bitmap, SVG, atau
[Tekstur](../types/textures.md) prosedural, dan `<Video>` untuk melapisi klip video
dalam sebuah adegan. Keduanya mendukung pemotongan membulat, mode `fit`, dan `Effect` GPU per lapisan.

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

Teruskan `Texture`, jalur gambar lokal, atau URL HTTPS ke `src`. `<Image>`
mendukung semua [format bitmap yang didekode oleh `Texture`](../types/textures.md#creating-and-loading-textures)
serta jalur dan URL SVG.

- Atur satu dimensi (`width` atau `height`) untuk mempertahankan rasio aspek, atau atur keduanya
  dengan `fit="cover"` untuk pemotongan di tengah.
- Pembulatan (`radius`, `rounded-lg`, `rounded-full`) memotong gambar itu sendiri,
  termasuk tekstur dan SVG.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

Untuk memproses piksel secara langsung sebelum ditampilkan, muat atau buat
[Tekstur](../types/textures.md), atau render tekstur prosedural dengan
[fungsi GPU](../functions.md#gpu-functions).

## Video

Klip `<Video>` mulai diputar saat lapisannya muncul.

- `offset` memilih stempel waktu awal pada sumber.
- `rate` menskalakan kecepatan pemutaran (`1` adalah kecepatan normal, `0.5` adalah setengah kecepatan).
- `loop=true` mengulang klip; saat pengulangan dimatikan, bingkai terakhir ditahan untuk
  sisa durasi lapisan.
- `Video` hanya merender bingkai video—tambahkan audio secara terpisah di Shrimply.
- Gunakan jalur relatif terhadap berkas `.ebi` untuk klip lokal. Klip jarak jauh di
  peramban memerlukan URL HTTPS yang dapat digeser (*seekable*) dengan CORS diaktifkan dan `Content-Range`
  diekspos.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

## Efek GPU

`effects` menjalankan daftar efek piksel GPU secara berurutan setelah merender `Image`,
`Video`, atau `Box` yang didukung `Material`. Terapkan efek piksel ke seluruh lapisan
[`Scene3D`](scene-3d.md) untuk menjaga urutan kedalaman.

```ebi
mut exposure = 0
<Image src={texture} width={60%}
    effects={[Effect.color_correction(exposure=exposure, saturation=0.8), Effect.posterize(levels=12)]}/>
animate(exposure, to=1, duration=1.4s, ease="smootherstep")
```

Efek yang tersedia meliputi `Effect.color_correction` (`exposure` dalam satuan *stop*, `hue`
sebagai sudut, `gamma`/`saturation`/`value` dengan nilai bawaan `1`), `invert`,
`posterize`, `duotone`, `threshold`, dan `channel_mixer`.
