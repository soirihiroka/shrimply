# Veri Türleri

Yerleşik türler arasında `Number`, `Bool`, `String`, `Color`, sayısal birimler,
`Fraction`, `Element`, `Font`, `Random`, `Option<T>`, `List<T, N>`, `Array<T>`,
`Dict`, `Data`, `DataFrame`, `Curve`, `Texture`, kayıtlar, numaralandırmalar ve
değişmez birleşimleri yer alır.

Bileşik ve alana özgü türler için ayrıntılı API'ler:

- [Koleksiyonlar](types/collections.md) — `List<T, N>`, dilimleme, `Array<T>`, `Dict`, `Counter`, `ChainMap` ve `OrderedDict`
- [DataFrame'ler ve SQL](types/dataframes-and-sql.md) — `DataFrame`, `Series` ve türlü `query<T>` SQL sorguları
- [Renkler](types/colors.md) — renk uzayları, karıştırma, algısal ayarlamalar ve dönüşümler
- [Eğriler](types/curves.md) — anahtar kareli eğriler ve geometrik yollar
- [Dokular](types/textures.md) — `Texture` oluşturma, filtreler, maskeler ve birleştirme

## Sayılar, birimler ve tam matematik

- **Tam aritmetik:** sayılar ve zaman, zaman çizelgelerinde kayan nokta sapması
  birikmemesi için denetimli rasyonel aritmetik kullanır. `Fraction(num, den)`,
  `.numerator` ve `.denominator` alanlarını sunar.
- **Süreler:** `0.5s`, `250ms`, `7m`, `4m1s`, `1s250ms` (`m`, `s`, `ms` azalan
  sırasındaki bileşik birimler).
- **Yerleşim ve açılar:** `pt`, `px` (`96px == 72pt`), `%`, `deg`. Uyuşmayan
  birimler açıkça hata verir.
- **Vektörler ve matrisler:** sayısal `List` türleri bileşen bazlı
  aritmetiği, `dot`, `norm`, `cross` ve `concat(a, b)` işlemlerini destekler.
  Satır öncelikli iç içe listeler (`List<List<Number, 3>, 2>`), matris `*`,
  `transpose` ve `inverse` işlemlerini destekler (64×64'e kadar).

### Skaler tür dönüştürmeleri ve çevrimler

İşlev çağrıları önce tam tür eşleşmesi dener, ardından argüman başına bir adet
desteklenen skaler tür dönüştürmesine izin verir (örneğin, bir `Number`
parametresine `"1.5"` aktarmak). Geçersiz bir dize dönüşüm hatasıyla başarısız
olur.

- Bir `Duration`, `Number` parametresine aktarıldığında, bir `Number`
  ifadesinden döndürüldüğünde ya da `2 + 500ms` veya `500ms < 1` gibi
  aritmetik/karşılaştırma işlemlerinde karıştırıldığında tam saniye değerine
  dönüştürülür. Bir süreyi bir sayıyla ölçeklendirmek `Duration` döndürür; iki
  süreyi bölmek birimsiz bir oran döndürür.
- Bir `Duration` parametresine aktarılan `Number` saniye olarak yorumlanır
  (`wait(0.5)`, `500ms` bekler).
- Bir `String` parametresine `Number` veya `Duration` aktarmak değeri
  `str(value)` gibi biçimlendirir (varsayılan süre biçimlendirmesi `"1s500ms"`
  gibi saniye ve milisaniye ya da `"1/3s"` gibi tam kesirler kullanır). İki
  yan tümce aynı sayıda tür dönüştürmesi gerektirdiğinde, Ebi daha az dize
  dönüşümü olanı tercih eder.

Açık kurucular ve ayrıştırıcılar:

- `float(value)` — ondalık veya süre dizelerini ayrıştırır ve süreleri saniyeye
  dönüştürür.
- `int(value)` — tam sayı veya süre dizelerini ayrıştırır, sayıları sıfıra
  doğru keser ve mantıksal değerleri `0` veya `1` değerine dönüştürür.
- `bool(value)` — sıfır/sıfır olmayan sayıları ve `"false"`/`"true"` dizelerini
  dönüştürür.
- `Duration(value)` — saniyeleri dönüştürür veya `"1s500ms"` gibi birim içeren
  dizeleri ayrıştırır.
- `try_int`, `try_float`, `try_bool`, `try_duration` — ayrıştırma başarısız
  olabileceğinde `Option<T>` döndürür.
- `str(value, format=...)` — herhangi bir değeri metin olarak biçimlendirir.

## Dizeler ve biçimlendirme

Normal dizeler, `f` öneki olmadan ifadeleri ve Python tarzı biçim
belirtimlerini enterpole eder. Ham `r"..."` dizeleri standart kaçış dizilerini
(`\n`, `\"`) korurken süslü parantezleri olduğu gibi bırakır. Çift süslü
parantezler düz süslü parantez yazar. Üçlü tırnaklar (`"""..."""` /
`'''...'''`) çok satırlı metni korur.

```ebi-demo
let num = 42
let binary = "bits={num:08b}"
let fraction = "share={0.125:.1%}"
let literal = r"{this is literal text}"
mut count = 1
sig caption = "count={count}"
count = 2
{binary=binary, fraction=fraction, literal=literal, caption=caption}
```

`str(value, format="08b")` aynı biçimlendiriciyi kullanır (`b`, `o`, `x`, `X`,
`d`, `c`, `f`, `F`, `e`, `E`, `g`, `G`, `%`, `conversion="s"|"r"|"a"`,
hizalama, doldurma, işaret ve duyarlılık; yerel ayar `n` reddedilir).

Dize yöntemleri Unicode skaler değerleri üzerinde çalışır: `len()` (veya
`len(text)`), `trim()`, `split(separator)` (boş olmayan ayırıcı, boş parçaları
korur), `replace(from, to)` ve `pad_start` / `pad_end` /
`pad_center(width, fill?)` (tek karakterlik doldurma, varsayılan olarak boşluk).

## Kayıtlar, numaralandırmalar, seçenekler ve birleşimler

Kayıt türleri yapısaldır ve `&` ile `-` kullanılarak birleştirilir:

```ebi
type RunInfo = { run: String, n: Number }
type Measurements = { x: Number, y: Number }
type Sample = RunInfo & Measurements
type Coordinates = Sample - RunInfo
```

- **Numaralandırmalar** yükleri ve kapsamlı [`match`](syntax.md#match-statements)
  kullanımını destekler.
- **`Option<T>`** isteğe bağlı bir değeri (`Some` / `None`) temsil eder. Bir
  değeri çıkarmak veya varsayılan bir değere dönmek için
  `option.unwrap(default)` kullanın.
- **Dize değişmezi birleşimleri** kapalı seçenek kümelerini tanımlar ve `type`
  ile adlandırılabilir:

```ebi-demo
type Variant = "before" | "after"
fn select_variant(variant: Variant): Variant { return variant }
select_variant("before")
```

Standart kitaplık `Easing` ve `EditAnimation` türlerini sağlar ve
`type AnimationType = "type" | "morph"` gibi daha dar takma adlar
tanımlayabilirsiniz.

## Rastgele değerler

`Random(seed=42)` belirlenimci (deterministik) bir rastgele kaynak oluşturur
(tohum değeri varsayılan olarak `0`'dır). Tohumlar ve örnek dizinleri negatif
olmayan 64 bit tam sayılardır. Her yöntem açık bir örnek dizini alır; böylece
herhangi bir sırada örnekleme yapmak özdeş sonuçlar verir:

```ebi-demo
let rng = Random(seed = 42)
let x = rng.number(0, min = -40%, max = 40%)
let count = rng.integer(1, min = 1, max = 5)
let visible = rng.chance(2, probability = 0.75)
let direction = rng.choose(3, [-1, 1])
{x=x, count=count, visible=visible, direction=direction}
```

`number` ve `integer`, `min` değerini içerir ve `max` değerini hariç tutar.
Sınırlar olmadan `number`, `[0, 1)` aralığından örnekler; yüzdeleri, süreleri
veya açıları doğrudan örneklemek için eşleşen birim sınırları aktarın.
`integer` her iki sınırı da gerektirir, `chance` `[0, 1]` aralığında bir
olasılık alır ve `choose` boş olmayan bir listeden veya diziden bir öğe seçer.
