# Görüntü ve Video

Bit eşlemleri, SVG'leri veya prosedürel
[Dokuları](../types/textures.md) görüntülemek için `<Image>`, bir sahnede video kliplerini katmanlamak için `<Video>`
kullanın. Her ikisi de yuvarlatılmış kırpmayı, `fit` modlarını ve katman başına GPU `Effect` efektlerini destekler.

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

[MDN'den çiçek klibi](https://github.com/mdn/shared-assets/tree/main/videos) ve [Роман Рябенко tarafından yaban arısı klibi, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## Görüntü

`src` özelliğine bir `Texture`, yerel bir görüntü yolu veya bir HTTPS URL'si geçirin. `<Image>`,
[`Texture` tarafından kodu çözülen tüm bit eşlem biçimlerini](../types/textures.md#creating-and-loading-textures)
ve ayrıca SVG yollarını ve URL'lerini destekler.

- En-boy oranını korumak için tek bir boyut (`width` veya `height`) ayarlayın ya da
  ortalanmış kırpma için her ikisini birden `fit="cover"` ile ayarlayın.
- Yuvarlatma (`radius`, `rounded-lg`, `rounded-full`), dokular ve SVG'ler dahil olmak üzere
  görüntünün kendisini kırpar.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

Görüntülemeden önce pikselleri doğrudan işlemek için bir
[Doku](../types/textures.md) yükleyin veya oluşturun ya da bir
[GPU fonksiyonu](../functions.md#gpu-functions) ile prosedürel dokular işleyin.

## Video

Bir `<Video>` klibi, katmanı göründüğünde oynatılmaya başlar.

- `offset`, kaynaktaki başlangıç zaman damgasını seçer.
- `rate`, oynatma hızını ölçekler (`1` normal hızdır, `0.5` yarı hızdır).
- `loop=true` klibi yineler; döngü kapalıyken katmanın geri kalanı boyunca
  son kare sabit kalır.
- `Video` yalnızca video karelerini işler; sesi Shrimply içinde ayrı olarak ekleyin.
- Yerel klipler için `.ebi` dosyasına göreli bir yol kullanın. Tarayıcıdaki uzak
  klipler, CORS etkinleştirilmiş ve `Content-Range` başlığı dışa açılmış,
  aranabilir bir HTTPS URL'si gerektirir.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

## GPU efektleri

`effects`, bir `Image`, `Video` veya `Material` destekli `Box` işlendikten sonra
bir GPU piksel efektleri listesini sırayla çalıştırır. Derinlik sıralamasını korumak için
piksel efektlerini tüm [`Scene3D`](scene-3d.md) katmanına uygulayın.

```ebi
mut exposure = 0
<Image src={texture} width={60%}
    effects={[Effect.color_correction(exposure=exposure, saturation=0.8), Effect.posterize(levels=12)]}/>
animate(exposure, to=1, duration=1.4s, ease="smootherstep")
```

Kullanılabilir efektler arasında `Effect.color_correction` (durak cinsinden `exposure`,
açı olarak `hue`, varsayılanı `1` olan `gamma`/`saturation`/`value`), `invert`,
`posterize`, `duotone`, `threshold` ve `channel_mixer` bulunur.
