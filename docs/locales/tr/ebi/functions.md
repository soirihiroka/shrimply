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
[GPU Gölgelendiricilerine](graphics/shaders.md) geçirilebilir.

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
