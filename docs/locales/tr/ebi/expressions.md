# Özellik İfadeleri

Bir denetleyici özelliğini [Ebi](syntax.md) ile yönlendirmek için özelliğin
yanındaki kod düğmesini kullanın. İfade, özelliğin normal veya anahtar kareli
`value` değerini alır ve geçerli klip zamanında değerlendirilir; son ifade
yeni değeri üretir.

```ebi
value + sin(t)
```

Masaüstünde ifadeleri düzenlerken satır içi yapay zeka tamamlamaları için
[GitHub Copilot entegrasyonuna](../editor/integrations/copilot.md) bakın.

## İfade yazma

Bir betik dallandığında `return` kullanın. Koşulların etrafındaki parantezler isteğe bağlıdır:

```ebi
if t < 1s {
    return value
} else if t < 2s {
    return value * 2
}
value * 3
```

Bir değer seçmek için `condition ? yes : no` kullanın; yalnızca seçilen dal çalışır:

```ebi
t < 1 ? 0 : 100
```

Özellik ifadeleri matematiği, listeleri, tür belirtilmiş işlevleri, yerel değişkenleri ve [paylaşılan değerleri](variables.md#sharing-values-between-clips) destekler. Sahne oluşturma, animasyon zamanlama, kaynak okuma ve içe aktarma işlemleri bir [Ebi sahnesi](elements.md) gerektirir.

Örneğin bu ifadeyi **Position** üzerine koyun. **Signals** altında **Gain** değerini istediğiniz mesafeye ayarlayın ve **Level source** için `wave` gibi sayısal bir dışa aktarım seçin. Yerel varsayılanlarla klip 25 piksel sağa hareket eder. Diğer ifadeler ve sahneler `offset` değerini kaynak olarak kullanabilir.

```ebi
sig level = reflect(0.25)
let gain = reflect(100)
export sig offset = level * gain
value + [offset, 0]
```

Anahtar kareli bir sayısal özelliği değiştirmeden paylaşmak için ilk satıra `export sig amount = value`, son satıra ise `value` yazın.

## Özellik değerleri

* Sayılar `value` ve `x` değerlerini sunar.
* 2B ve 3B vektörler `value` değerini sabit boyutlu sayısal bir liste olarak sunar
  ve `x`, `y` ile (3B için) `z` sağlar. Aynı boyutta bir liste döndürün.
* Renkler bir `Color` ile `0..1` aralığında `r`, `g`, `b` ve `a` kanallarını sunar.
  `Rgb(r, g, b, alpha=0.5)` veya `Hsv(120deg, 0.8, 1)` gibi bir Ebi rengi döndürün.
* Mantıksal değerler ve metinler `Bool` ve `String` döndürür. Ayrık bir seçim için
  seçenek anahtarını bir dize olarak döndürün.

Animasyonlu bir konuma doğrudan bir vektör ekleyin:

```ebi
value + [0, sin(t * 4) * 20]
```

## Proje değerleri ve zaman

* `t`, klibin ifade zamanıdır (`time` ve `local_t` takma adlarıdır). Bu değerler
  ve `duration`, bir `Number` olarak kullanıldığında saniyeye dönüşen Ebi'nin
  kesin `Duration` türünü kullanır.
* `fps`, kesin `Rate` türünü kullanan etkin kare hızıdır; bir süreyi `fps` ile
  çarpmak kare sayısını verir.
* `canvas_width` ve `canvas_height` proje tuvali boyutlarını verir.
  `media_width` ve `media_height` (`source_width` / `source_height` takma adları)
  kaynak boyutlarını verir veya tuvale geri döner.
* `seed`, geçerli öğe ve zaman için deterministik bir tam sayıdır.

`frame_index(t, fps)` içinde bulunulan kare dizinini döndürür.
`timecode(frame, fps, drop_frame=false)` negatif olmayan bir kareyi SMPTE zaman kodu
olarak biçimlendirir ve `timecode_parts` ise `{hours, minutes, seconds, frames}` döndürür:

```ebi
timecode(frame_index(t, fps), fps, drop_frame=true)
```

## Matematik ve ses

`sin`, `cos` ve `tan` radyan veya `45deg` gibi bir açı alır.
`lerp(a, b, progress)` sayılar veya eşleşen sayısal listeler arasında ara değer hesaplar.
`trunc` bir sayının kesirli kısmını atar.

`random()`, `[-1, 1)` aralığında deterministik bir örnek döndürür. `shake()` geçerli
zamanda pürüzsüz gürültü üretir—hızını kontrol etmek için boyutsuz bir faz ve
bağımsız eksenler için farklı tohumlar geçirin:

```ebi
let phase = t * 8
value + [shake(phase, 0), shake(phase, 1)] * 12
```

`vol()` tam ses miksinin `0..1` aralığındaki geçerli tepe genliğini döndürür.
`vol([0, 2])` sıfır tabanlı ses izlerini seçer. `mouth()` ve `mouth([0, 2])`
aynı iz seçme kurallarını izler; [Dudak Senkronizasyonu](lip-sync.md) sayfasına bakın.

## Hatalar

Bir ifade boş olduğunda, devre dışı bırakıldığında, başarısız olduğunda veya yanlış tür döndürdüğünde
Shrimply, özelliğin normal veya anahtar kareli değerine geri döner.
