# Fonksiyonlar

Bir fonksiyona tür tanımlı parametreler ve bir dönüş türü verin, ardından onu adıyla veya
[XML etiketi sözdizimi](syntax.md#xml-tag-syntax) ile çağırın.

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

Genel (generic) fonksiyonlar tür parametresi varsayılanlarını (`<T = Data>`) ve
kısıtlamalarını (`<T: Numeric>`) destekler. Tür argümanlarını bildirim sırasına göre
geçirin veya `choose<Right = String>(...)` örneğindeki gibi adlandırın. Konumsal
argümanlar adlandırılmış olanlardan önce gelir. Atladığınız bir tür argümanı yine de
çıkarılabilir veya bildirilen varsayılanını kullanabilir. Genel tür takma adları da
adlandırılmış argümanları kabul eder.

## Saf fonksiyonlar ve yetenekler

Fonksiyonlar varsayılan olarak saftır: argümanlarını, değiştirilemez dış `let`
değerlerini ve saf yardımcıları okuyabilir ve yerel geçici değişkenleri
değiştirebilirler. Dış durumu okumak veya yazmak, canlı sinyaller almak ya da harici
okumalar gerçekleştirmek bildirimde açık yetenekler gerektirir:

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` değiştirilebilir parametrelere ve gözlemlenebilir yazmalara izin verir.
- `sig` canlı sinyal parametrelerine ve sinyal dönüşlerine izin verir.
- `ref` dış değiştirilebilir/sinyal durumunun veya harici kaynakların okunmasına izin verir.

Yetenekler bir fonksiyonun türünün parçasıdır (`fn (value: Number): Number` veya
`fn<ref> (): Number` gibi) ve çağıran taraf, çağırdığı fonksiyonların gerektirdiği
her yeteneğe izin vermelidir. Boole `assert(condition, message=...)` ve salt okunur
veri sorguları saftır.

## Sinyal parametreleri ve dönüş değerleri

Normal bir parametre çağrı anındaki geçerli değeri örnekler. Değerleri canlı tutmak
için bir parametreyi ve dönüş türünü `sig` ile işaretleyin (ve fonksiyona `<sig>`
yeteneğini verin):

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

Bir `sig` parametresi sabitleri de kabul eder. Canlı bir liste döndürmek için
`: sig List<Number>` yazın.

## İsimsiz fonksiyonlar

İsimsiz fonksiyonlar aynı tür tanımlı parametre ve dönüş sözdizimini kullanır ve
sözlüksel bağlamaları yakalar:

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## Kısmi uygulama

Kalan parametreler için yeni bir fonksiyon oluşturmak üzere, tek tümceli bir fonksiyona
en az bir zorunlu argümanı açık bırakarak bir veya daha fazla adlandırılmış argüman
sağlayın. Ebi bağlı argümanları hemen tür denetiminden geçirir. Tüm zorunlu argümanlar
sağlandığında Ebi fonksiyonu çağırır ve atlanan tüm isteğe bağlı parametreleri
varsayılanlarıyla doldurur.

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

Normal bağlı argümanlar kısmi fonksiyon oluşturulduğunda örneklenirken, bağlı `sig`
parametreleri canlı kalır. Kısmi fonksiyonlar argüman olarak geçirilebilir,
döndürülebilir, kayıtlarda veya listelerde saklanabilir ya da
[GPU fonksiyonlarına](#gpu-functions) geçirilebilir.

## Korumalı fonksiyon tümceleri

Bir fonksiyon, dize değişmezleri veya sayısal daraltmalarla seçilen birden fazla
ayrık tümce bildirebilir:

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int`, `Number` türünün bir tam sayı daraltmasıdır. Karşılaştırmalar eşleşen
birimler gerektirir (`Duration <= 1s` gibi). Tümce etki alanları kanıtlanabilir şekilde
ayrık olmalıdır—çakışan tümceler kaynak sırasına göre çözülmek yerine derleme hatası
verir.

## Fonksiyon belgelendirmesi

Bir fonksiyonu belgelemek için doğrudan fonksiyon bildiriminin üstüne ardışık `#` veya
`##` yorum satırları koyun. Dil sunucusu Markdown özetini üzerine gelindiğinde,
tamamlamada ve imza yardımında işler. Parametreler için `@param`, sonuç için
`@returns` ve örnekler için `@example` kullanın:

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

Her tümceyi açıklamak için aşırı yükleme tümcelerinin üstüne ayrı belge yorumları yazın.

## GPU fonksiyonları

`ctx: ShaderContext` alan ve bir `Color` döndüren bir Ebi fonksiyonu, `ShaderTexture`
veya `Material.shader` aracılığıyla GPU üzerinde texel başına çalışabilir. Uniform'ları
ve canlı `sig` parametrelerini ada göre bağlamak için
[kısmi uygulama](#partial-application) kullanın:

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

### `ShaderContext` ve desteklenen alt küme

- `ctx.u`, `ctx.v` ve `ctx.uv` sol üstten normalleştirilmiş koordinatları verir.
- `ctx.resolution` piksel cinsinden doku boyutunu verir, `ctx.aspect` genişliğin
  yüksekliğe bölümüdür ve `ctx.dpi` görünüm alanı DPI değerini verir.
- Bağlı argümanlar tür denetimli kalır; bağlı `sig` parametreleri her karede
  örneklenir ve GPU dokusunu otomatik olarak günceller.
- `Image` karesinin piksel boyutlarıyla eşleştirmek için `ShaderTexture` üzerinde
  `size` parametresini atlayın veya sabit çözünürlüklü bir [Doku](types/textures.md)
  için `size` geçirin.
- Desteklenen bağlı giriş türleri: birimsiz `Number`, `Bool`, `Color` ve sabit
  boyutlu sayısal listeler.
- Desteklenen gövde yapıları: aritmetik, karşılaştırmalar, `let`, `if`, `return`,
  sabit liste indeksleme, `Rgb`, değişmez `Color`, RGB kanal okumaları, desteklenen
  matematik fonksiyonları ve saf yardımcılara doğrudan çağrılar. GPU değerlendirmesi
  32 bit kayan noktalı sayılar kullanır; normalleştirilmiş sonlu renk kanalları döndürün.

### CPU ve GPU üzerinde matematik

Normal Ebi kodu ile doku, materyal, köşe ve parça gölgelendiricileri skaler ve vektör
işlemlerini paylaşır. Skaler işlemler `fract`, `lerp`, `smoothstep`, `clamp` ve
trigonometriyi içerir. Vektör işlemler `dot`, `norm`, `normalize` ve `cross`
işlemlerini içerir. Gölgelendirici vektörleri için iki ila dört sayılık, `cross` için
üç sayılık sabit uzunluklu listeler kullanın. Sıfır vektörünü normalleştirmek sıfır
döndürür.

Her iki gradyan gürültü fonksiyonu da iki öğeli bir `List<Number, 2>` alır ve
`[value, dx, dy]` döndürür; burada `dx` ve `dy` giriş koordinatlarına göre analitik
kısmi türevlerdir. Bunları normal Ebi kodunda ve örgü (mesh) köşe ve parça
gölgelendiricilerinde kullanın.

| Fonksiyon | Kafes ve enterpolasyon |
| --- | --- |
| `perlin_noise([x, y])` | Kare kafes üzerinde beşinci derece enterpolasyonlu geliştirilmiş Perlin gürültüsü. |
| `simplex_noise([x, y])` | Üçgen kafes üzerinde radyal düşüşlü simpleks gradyan gürültüsü. |

### WGSL dışa aktarma

`shader_wgsl(shader = ripple_shader)` bir GPU geçişi çalıştırmadan üretilen WGSL
hesaplama kaynağını döndürür. Bir WebGPU konağı grup 0 bağlama 0'a bir RGBA8 depolama
dokusu bağlar ve 8×8 çalışma grupları halinde dağıtır. Bağlama 1, DPI ile başlayan
ve ardından üretilen kaynakta adlandırılan ofsetlerde bağlı argümanları içeren salt
okunur paketlenmiş 32 bit kayan noktalı bir arabellektir (`Bool` 0/1 kullanır; `Color`
düz sRGBA kanallarını kullanır).
