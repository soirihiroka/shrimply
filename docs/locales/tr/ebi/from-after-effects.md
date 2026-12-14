# After Effects'ten Geçiş

After Effects ifadeleri JavaScript veya ExtendScript kullanır. Shrimply ifadeleri
[Ebi](syntax.md) kullanır. Aşağıdaki örnekler yaygın kalıpları dönüştürür.

`value` ifadeden önceki özelliktir. `t` kesin klip zamanıdır.
Bir ifade düz bir sayıya ihtiyaç duyduğunda Ebi, değerini saniye cinsinden kullanır.
Kullanılabilir girdiler ve işlevler için [Özellik İfadeleri](expressions.md) sayfasına bakın.

## Sürekli hareket

Bu, saniyede 40 derece döndürür:

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
time * 40
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
t * 40
```

</figure>

</div>

## Değişkenler

- `let`, bağlama çalıştığında bir anlık görüntü alır. Korumak istediğiniz değerler için kullanın.
- `mut`, yeniden atayabileceğiniz bir değişken oluşturur.
- `sig`, bir Ebi sahnesinde canlı bir formül oluşturur. Bağlı olduğu bir değer
  değiştiğinde sinyal yeni değeri kullanır. Özellik ifadeleri zaten her örnekte
  çalışır, bu nedenle bu ifadelerde `let` ve `mut` kullanın. Bkz.
  [Bağlamalar ve tepkisellik](variables.md#bindings-and-reactivity).

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
speed = 40;
speed = 20;
time * speed
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
let initial_speed = 40
mut speed = initial_speed
speed = 20
t * speed
```

</figure>

</div>

## Kıpırdama ve sarsıntı

`wiggle(frequency, amount)` geçerli değer etrafında değişir. Saniye cinsinden
zamanı frekansla çarpın. `shake` sonucunu miktar ile ölçekleyin
ve geçerli değere ekleyin.

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
wiggle(5, 20)
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
value + shake(t * 5) * 20
```

</figure>

</div>

2B bir özellik için her eksene kendi tohumunu verin:

```ebi
[
  x + shake(t * 5, 0) * 20,
  y + shake(t * 5, 1) * 20
]
```

## Salınım

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
value + Math.sin(time * 4) * 20
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
value + sin(t * 4) * 20
```

</figure>

</div>

## Değerleri yeniden eşleme

Sınırlandırılmış bir ilerleme değerine sahip `lerp`, `linear` işlevinin yerini alır. Bu,
iki saniye içinde 0'dan 100'e hareket eder:

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
linear(time, 0, 2, 0, 100)
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
lerp(0, 100, clamp(t / 2s, 0, 1))
```

</figure>

</div>

## Koşullar

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
time < 1 ? 0 : 100
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
t < 1 ? 0 : 100
```

</figure>

</div>

## Shrimply'de bulunmayanlar

`thisComp`, `thisLayer` veya başka bir özelliğe bağlantı yoktur.
İfadeler anahtar kareleri okuyamaz, bu nedenle `loopIn()`, `loopOut()` ve
`valueAtTime()` çağrılacak bir şeye sahip değildir.

Tekrar stratejisini destekleyen bir klibi döngüye almak için denetleyicide **Seçenekler → Tekrar** bölümünü açın
ve **Strateji** ayarını **Tekrar** veya **Pinpon** olarak belirleyin.
