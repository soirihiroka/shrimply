# Söz Dizimi

## Deyimler, bloklar ve yorumlar

* Bloklarda süslü parantez `{ ... }` kullanılır. Girintileme yalnızca görsel amaçlıdır.
* Bir deyimi noktalı virgülle ya da sonraki belirtecin deyimi sürdüremediği
  bir yeni satırla sonlandırın. `(` veya `[` ile başlayan yeni bir satır bir
  çağrı veya dizin ifadesini sürdürür; burada ayrı bir deyim başlatmak için
  noktalı virgül kullanın.
* Dönüş değerini `return` ile aynı satırda tutun veya çok satırlı bir değer
  için o satırda bir parantez açın. Yalın bir `return`, `Unit` üretir.
* Yorumlar dizeler dışında `#` ile başlar ve satır sonuna kadar sürer
  (onaltılık renkler tırnak içine alınmalıdır: `Color("#3584e4")`). Bir işlevin
  üzerindeki ardışık `#` veya `##` satırları
  [işlev belgelerine](functions.md#function-documentation) dönüşür.
* Adlandırılmış argümanlar ve kayıt değerleri `=` kullanır (`wait(duration=1s)`,
  `{ field = value }`). İki nokta üst üste türleri bildirir (`name: Type`) ve
  sözlük girdilerini ayırır (`{"key": value}`).
* İmzalarda `?` isteğe bağlı bir argümanı belirtir (`name?: String`).
* `"home" / "user"`, ana platformun yol kurallarını kullanarak yol bölümlerini
  birleştirir (Unix'te `"home/user"`, Windows'ta `home\user`).

## Koşullu ifadeler

`if ready { ... }` veya `if (ready) { ... }` kullanın ve dalları `else if` ile
zincirleyin. Bir değer seçmek için `ready ? 1 : 0` kullanın; yalnızca seçilen dal
çalışır. `a ? 1 : b ? 2 : 3` gibi iç içe koşullu ifadeler `a ? 1 : (b ? 2 : 3)`
şeklinde gruplanır.

## Match deyimleri

Bir dize veya numaralandırma (enum) değerine göre dallanmak için `match`
kullanın. Her `case` bir bloğa sahiptir ve yalnızca eşleşen blok çalışır.
Numaralandırma varyantları yükleri `case Variant(binding) { ... }` ile bağlar.
Kalan diğer değerler için sonda `case _` kullanın; kısıtlanmamış bir `String`
için bir varsayılan geri dönüş zorunludur.

```ebi-demo
fn priority(status: String): Number {
    match status {
        case "urgent" { return 0 }
        case "normal" { return 1 }
        case _ { return 2 }
    }
}
priority("urgent")
```

## Döngüler ve modüller

* `for item in collection { ... }` ve `repeat count { ... }` sınırlı hazırlık
  döngüleri çalıştırır. Özyineleme reddedilir.
* `import`, modülleri geçerli modüle göre çözümler ve döngüleri denetler. İçe
  aktarılan modüller hiçbir zaman animasyonları otomatik olarak oynatmaz.

## XML etiketi söz dizimi

Bir XML etiketi, yerleşik [öğeler](elements.md) veya kullanıcı tanımlı
[işlevler](functions.md) fark etmeksizin herhangi bir işlevi adlandırılmış
argümanlarla çağırır. İşlev herhangi bir tür döndürebilir.

```ebi-demo
fn badge(numeric: Number, mode: "short" | "long", label: String, active: Bool): String {
    return "{label} {numeric} {mode} {active}"
}

<badge numeric-1 mode-short label="Take" active />
```

* Yalın `active` kullanımı `true` sağlar; bir `Bool` argümanının atlanması
  `false` sağlar. Hesaplanan bir değer için `active={expression}` kullanın.
* Sayısal bir argüman `numeric-1`, negatif değerler için `numeric--1` veya
  `width-24pt` gibi bir birim kullanabilir.
* Dize değişmezi birleşimi seçeneği `mode-short` biçiminde kullanılabilir.
  Kısıtlanmamış bir `String` için `label="Take"` yazın.
* Stil yardımcıları aynı parametre adlarıyla eşleşir; örneğin `w-24`, punto
  cinsinden bir `width` argümanı sağlar.

Etiketler arasındaki iç içe içerik `children` listesi olarak aktarılır. Bir öğe
listesindeki düz metin bir `Text` öğesine dönüşür; bunun yerine bir `String`
değeri aktarmak için dize ifadesini süslü parantez içine alın (`{"hello"}`).
Genel işlevler tür argümanlarını argümanlardan ve alt öğelerden çıkarır veya
etiket üzerinde açık tür argümanları kabul eder:

```ebi-demo
fn collect<T>(children: List<T>): List<T> { return children }
fn identity<T>(value: T): T { return value }

<collect>
    <identity<Number> value-3 />
    {4}
</collect>
```

Satır içi bir alt işlev, animasyonlu özelliklere sahip sabit bir öğe
döndürebilir. Bu değerleri `sig` parametreleri olarak aktarın ve alt öğenin
özelliklerinde kullanın.
