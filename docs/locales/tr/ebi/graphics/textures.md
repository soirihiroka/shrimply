# Dokular

`Texture`, koddan oluşturabileceğiniz, yerel bir yoldan veya URL'den
yükleyebileceğiniz, bir QR kodundan üretebileceğiniz, bir
[GPU gölgelendiricisi](shaders.md#2d-pixel-shaders) ile GPU üzerinde
sentezleyebileceğiniz, sinyallerle tepkisel olarak işleyebileceğiniz ve bir
[`Image`](../elements/media.md) öğesinde görüntüleyebileceğiniz değişmez bir
2B piksel arabelleğidir.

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


## Doku oluşturma ve yükleme

```ebi-signature
read<Texture>(path: String): Texture
Texture(size: List<Number, 2>, pixels?: List<Color>, fill?: Color): Texture
Texture.qr_code(data: String, ec: "L" | "M" | "Q" | "H" = "M", quiet_zone: Number = 4, dark: Color = Color("#000000"), light: Color = Color("#ffffff"), module_size: Number = 1, version?: Number, mask?: Number, boost_ec: Bool = false): Texture
```

`read<Texture>`, `.ebi` dosyasına göre göreceli bir yolu (örneğin
`"images/earth.jpg"`) veya bir HTTPS URL'sini kabul eder (tarayıcıda sunucunun
CORS'a izin vermesi gerekir). Desteklenen bit eşlem biçimleri: PNG, JPEG, AVIF, WebP, HEIF/HEIC, JPEG XL,
GIF, BMP, TIFF, ICO, Radiance HDR, OpenEXR, DDS, Netpbm (PBM, PGM, PPM, PAM),
Farbfeld ve TGA. Hareketli görüntüler varsayılan veya ilk karelerini yükler.

Satır öncelikli sırada `pixels` geçin veya düz bir renk
için `fill` kullanın (varsayılan olarak saydamdır).

```ebi
let photo = read<Texture>("images/earth.jpg")
<Image src={photo.grayscale()} width={170pt} height={170pt} fit="cover" rounded-lg/>
```

`Texture.qr_code`, UTF-8 metnini standart bir ISO/IEC 18004 QR kodu
`Texture` öğesine kodlar. `ec` (`"L"`, `"M"`, `"Q"` veya `"H"`), modül
cinsinden `quiet_zone` kenar boşluğu (varsayılan `4`), `dark`/`light`
renkleri, isteğe bağlı sabit `version` (`1..40`) ve `mask` (`0..7`) ile
`boost_ec` seçeneklerini belirleyebilirsiniz. Varsayılan `module_size=1`
değerinde her piksel bir QR modülüne karşılık gelir; böylece `.size()` ve
`.pixel([x, y])` modülleri doğrudan okur ve `<Image>` /
[`<QrCode>`](../elements/media.md#qr-code) görüntüyü keskin biçimde ölçekler.
Ortaya bir rozet birleştirirken veya piksel filtreleri uygularken
`module_size` değerini artırın:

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

## Geometri ve filtreler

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

Koordinatlar piksel cinsindendir. `crop` ve `pixel` negatif olmayan tam sayılar
gerektirir, `pad` varsayılan olarak ortalar, döndürme saat yönündedir ve
filtreleme alfayı doğrusal ışıkta işler.

`sample`, sol üstte `[0, 0]` olacak şekilde normalize edilmiş koordinatlar
kullanır ve düz alfalı doğrusal RGBA'yı çift doğrusal olarak enterpole eder.
HDR görüntüler 1'in üzerinde RGB değerleri döndürebilir. Bir panoramanın
ek yerinden sarmalamak için `repeat_x=true` ayarlayın. Dikey koordinat kenara
sabitlenir. Dokuları GPU üzerinde örneklemek için bir
[mesh fragment gölgelendiricisine](shaders.md#3d-mesh-shaders) parametre
olarak bağlayın. Bir fragment fonksiyonu en fazla dört farklı doku
kullanabilir.

Filtre parametrelerini zaman içinde canlandırmak için bir sinyal geçin:

```ebi
let pattern = tile.resize(size=[12,12], filter="nearest").tile(size=[72,72])
mut radius = 0
sig filtered = pattern.blur(radius=radius)
<Image src={filtered} width={162pt}/>
animate(radius, to=4, duration=1.4s, ease="smootherstep")
```

## Renk, maskeler ve birleştirme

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

- Çarpanlar negatif değildir (`1`, kanalı değiştirmeden bırakır).
- `blend` eşit boyutlar gerektirir ve [`Color.mix`](../graphics.md#mixing-colors)
  ile aynı uzayları kullanır.
- `mask` aynı boyuttaki bir maske dokusunu kullanarak alfayı çarpar
  (`channel="alpha"` veya `"luma"`), `with_alpha` alfayı değiştirir ve
  `cutout` ikili alfa üretir.
- `composite`, herhangi bir boyuttaki dokuyu işaretli bir piksel kaydırmasıyla
  üst üste bindirir ve temel sınırlara kırpar.
- `draw`, Ebi'nin WebGPU işleyicisi ile bir 2B `Element` anlık görüntüsü
  oluşturur (SVG'ler yerine bit eşlemler veya Ebi şekilleri kullanın ve
  `ShaderTexture`'a açık bir `size` verin):

```ebi
let mask = Texture(size=[96,96]).draw(
    <Box w-54 h-54 rounded-full fill="white" x_align={Align.Center} y_align={Align.Center}/>
)
let accent = Texture(size=[24,24], fill=Color("orange3")).with_alpha(alpha=0.8)
let layered = pattern.mask(mask=mask).composite(over=accent, at=[56,56])
```

Tüm `Texture` yöntemleri değişmez değerler döndürür ve sinyalleri kabul eder.
Görüntüleri, SVG'leri, videoları, `<QrCode>` öğelerini ve katman başına GPU
`Effect` öğelerini görüntülemek için [Görüntü ve Video](../elements/media.md)
sayfasına bakın.
