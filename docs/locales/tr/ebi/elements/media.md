# Görüntü ve Video

Bit eşlemleri, SVG'leri, prosedürel [Dokuları](../graphics/textures.md) veya [2B piksel gölgelendiricilerini](../graphics/shaders.md#2d-pixel-shaders) görüntülemek için `<Image>`, bir sahne içinde video kliplerini katmanlamak içinse `<Video>` kullanın. Her ikisi de yuvarlatılmış kırpma, `fit` modları ve katman başına [GPU piksel `Effect`leri](../graphics/materials-and-effects.md#gpu-pixel-effects) destekler.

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

`src` özniteliğine bir `Texture`, `ShaderTexture(...)`, `.ebi` dosyasına göreli bir yol veya bir HTTPS URL'si verin. `<Image>`, SVG dosyalarının ve URL'lerinin yanı sıra [`Texture` tarafından kodu çözülen tüm bit eşlem formatlarını](../graphics/textures.md#creating-and-loading-textures) kabul eder.

- En-boy oranını korumak için `width` veya `height` değerlerinden birini, ortalanmış kırpma içinse `fit="cover"` ile her ikisini birden ayarlayın.
- Köşe yuvarlatma (`radius`, `rounded-lg`, `rounded-full`) dokuları, bit eşlemleri ve SVG'leri aynı şekilde kırpar.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

### Bir SVG'nin bir bölümünü canlandırma

Yalnızca o alt ağacı oluşturmak için `part="needle"`, geri kalan her şeyi oluşturmak içinse `exclude="needle"` kullanarak çizilebilir bir SVG öğesinin veya grubunun `id` değerini (`#` olmadan) hedefleyin. Her iki katman da SVG'nin viewBox'ını, üst dönüşümlerini, maskelerini ve kırpmalarını korur ve görüntü çerçevesinin merkezi etrafında döner (bu [kadran SVG'sinde](../../img/ebi-dial.svg) olduğu gibi):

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

Her `<Image>`, ana çizim ağacında en fazla bir benzersiz `id` seçer (`<defs>` içindeki kimlikler ya da eksik/yinelenen kimlikler hazırlık aşamasında hata verir).

## Video

Bir `<Video>` katmanı zaman çizelgesine yerleştirildiğinde oynatmaya başlar:

- `offset`, kaynak medyadaki başlangıç zaman damgasını seçer.
- `rate`, oynatma hızını ölçekler (`1` normal hızdır, `0.5` yarı hızdır).
- `loop=true` sürekli olarak tekrarlar; `false` olduğunda son kare sabit kalır.
- `<Video>` yalnızca görsel kareleri oluşturur; ses parçasını Shrimply içinde bir ses izine yerleştirin.
- Tarayıcıdaki uzak klipler, CORS etkinleştirilmiş ve `Content-Range` başlığı dışa açık, ileri/geri sarılabilir (seekable) bir HTTPS URL'si gerektirir.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```
