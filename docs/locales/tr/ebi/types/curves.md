# Eğriler

```ebi-demo-open
let route = Curve(keys=[
    Keyframe(time=0s, value=-138pt, interpolation="linear"),
    Keyframe(time=1s, value=0pt),
    Keyframe(time=2s, value=138pt),
    Keyframe(time=3s, value=-138pt)
])
mut position_x = -138pt
let track = <Box w-300 h-4 rounded-full bg-dark3 x_align={Align.Center} y_align={Align.Center}/>
let marker = <Box w-34 h-34 rounded-full fill="green3" position={[position_x,0pt]} x_align={Align.Center} y_align={Align.Center}/>
track
marker
animate(position_x, curve=route)
```

İlk anahtarın enterpolasyonunu `"hold"` olarak değiştirin. Nokta bir sonraki anahtara kadar ilk konumunda kalır. `"linear"` sabit bir hızda hareket ederken `"bezier"` anahtarlar arasında yumuşak geçiş yapar.

## Anahtar kareli değerler

`Curve<T>` zamanı sayısal bir skalere veya sabit boyutlu sayısal bir Listeye eşler.

```ebi-signature
curve.sample(time: Duration): T
curve.at(progress: Number): T
curve.duration(): Duration
```

`sample` tam bir zaman damgası kullanır; `at` ise 0..1 arasında normalleştirilmiş ilerleme kullanır. Anahtar aralığı dışındaki değerler en yakın uç noktayı tutar. Negatif zamanlar hata verir.

`animate`, bir süreyle birlikte `to=` veya `curve=` alır. Bir eğriyle kullanıldığında süre varsayılan olarak son zaman damgasına eşit olur; açıkça belirtilen bir süre ise zamanlamayı yeniden ayarlar. `ease`, `curve` ile birleştirilemez.

## Anahtar kare argümanları

`Keyframe(time: Duration, value: T, ...)`, `Curve(keys=[...])` içinde kullanılan bir kayıt döndürür. Tüm anahtarların eşleşen birimlere ve Liste uzunluklarına sahip olması gerekir.

| Argüman | Tür / varsayılan | Anlamı |
| --- | --- | --- |
| `time` | `Duration`; zorunlu | Zaman damgası; ilk anahtar sıfırdır, sonraki zamanlar kesin olarak artar. |
| `value` | Sayısal skaler veya sabit boyutlu sayısal Liste; zorunlu | Anahtardaki değer. |
| `interpolation` | `"bezier"` (varsayılan), `"linear"`, `"hold"` | Bu anahtarın bir sonrakine nasıl bağlandığı. |
| `tangents` | `"auto_clamped"` (varsayılan), `"auto"`, `"manual"` | Aşma sınırlamalı/sınırlamasız otomatik tutamaçlar veya manuel tutamaçlar. |
| `handle_in` / `handle_out` | İsteğe bağlı `{time: Duration, value: T}` | Bu anahtardan uzaklıklar; gelen zaman pozitif olmayan, giden zaman negatif olmayan değerdir. |

Shrimply içinde düzenlemek için anahtar Listesini yansıtın. Eğriler 2–4096 anahtara, en fazla 256 kanala ve 65.536 anahtar/kanal bileşenine izin verir; sonlu süre en fazla iki saattir. Tutamaçlar her segment içinde sıralı kalmalıdır.

## Geometrik yollar

`Curve(points=[[0,0], [10,20], [30,20]])` saat olmadan bir yol tanımlar. `at(progress)` yol boyunca mesafeyi örnekler; `direction(progress)` teğetini döndürür. İlerleme hızını kontrol etmek için skaler bir ilerleme değerini canlandırın. Zamanlı `sample`, `duration` ve `animate(curve=...)` anahtar kareler gerektirir.

`move_to` hedefi olarak 2B bir yol geçirin. İlk ve son noktaları öğenin başlangıç ve bitiş konumlarını belirler. Her noktada baştan sona aynı birimlerle iki `pt` koordinatı veya iki yüzde kullanın.

```ebi
let arc = Curve(points=[[-120pt, 80pt], [0pt, -75pt], [120pt, 80pt]])
marker.move_to(arc, duration=800ms)
```

Geometrik yollar varsayılan olarak doğrusal zamanlama kullanır ve `ease=` kabul eder. Anahtar kareli yollar kendi zaman damgalarını ve yumuşatma tutamaçlarını kullanır. Zamanlamalarını yeniden ayarlamak için `duration=` değerini ayarlayın.
