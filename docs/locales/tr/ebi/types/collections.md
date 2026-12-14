# Koleksiyonlar

Listeler ve sözlükler kalıcıdır ve anlık görüntüler arasında depolama alanını paylaşır: her düzenleme yeni bir değer döndürürken mevcut referanslar önceki içeriklerini korur.

`value.len()` ve `len(value)` dizeler, listeler, diziler, sözlükler, veri nesneleri/dizileri, DataFrame'ler ve seriler üzerinde birbirinin yerine çalışır. Aramalar da `items.get(0)` ve `data.keys()` gibi alıcı sözdizimini kullanır.

## Türlerde liste uzunlukları

`List<T, N>`, tam olarak `N` öğeden oluşan bir listeyi tanımlar. `N` değerini atlamak veya `_` yazmak uzunluğu belirsiz bırakır:

```ebi
let values = [1, 2, 3]                 # List<Number, 3>
let triple: List<Number, 3> = values
let arbitrary: List<Number> = values
let also_arbitrary: List<Number, _> = values
type Pair<T> = List<T, 2>
```

Tür denetleyicisi atamalarda, çağrılarda, dönüşlerde ve tür belirtilmiş okumalarda bilinen uzunlukları zorunlu kılar. `map`, `scan`, `sort` ve `reverse` uzunluğu korur; `zip` daha kısa olan uzunluğu alır; `concat` uzunlukları toplar.

## Liste işlemleri

Liste yöntemleri yeni değiştirilemez listeler döndürür ve adlandırılmış, jenerik, korumalı veya anonim geri çağırmalar kabul eder. Örneğin, `[1, 2].append(3).len()` ifadesi `3` olarak değerlendirilir.

```ebi-demo
fn square(value: Number): Number { return value * value }
fn positive(value: Number): Bool { return value > 0 }
fn combine(total: Number, value: Number): Number { return total + value }

let values = [-2, 1, 3, 3]
let squares = values.map(square)
let positives = values.filter(positive)
let total = values.fold(0, combine)
let running = values.scan(0, combine)
let distinct = values.sort().unique()
let insertion = distinct.bisect_right(3)
{squares=squares, positives=positives, total=total, running=running,
 distinct=distinct, insertion=insertion}
```

| Yöntem | Davranış |
| --- | --- |
| `append(v)` / `appendleft(v)` / `pop()` / `popleft()` | Bir listenin her iki ucunda deque tarzı düzenlemeler. |
| `get(index)` / `replace_at(index, value)` | Güvenli okuma (`Option`) veya değiştirilemez öğe değiştirme. |
| `map(callback)` / `flat_map(callback)` | Her öğeyi dönüştürür; `flat_map` döndürülen listeleri birleştirir. |
| `filter(callback)` | Koşul işlevi `true` döndüren öğeleri tutar. |
| `reduce(callback)` | İlk öğeden başlayarak birleştirir (boş listede başarısız olur). |
| `fold(initial, callback)` | Açık bir başlangıç değerinden başlayarak birleştirir. |
| `scan(initial, callback)` | Her öğeden sonra biriktiriciyi döndürür (uzunluğu korur). |
| `any` / `all` / `find` / `position` | Kısa devreli koşullar (`find` ve `position`, `Option` döndürür). |
| `enumerate()` / `zip(other)` | `{index, value}` veya `{left, right}` kayıtları döndürür (`zip` daha kısa listede durur). |
| `take(count)` / `drop(count)` / `slice(start=..., end=..., step=...)` | Dilim sözdizimiyle aynı kuralları kullanarak alt listeler seçer. |
| `reverse()` | Kaynağı değiştirmeden sırayı tersine çevirir. |
| `sort(key=..., reverse=false)` | Kararlı sıralama; isteğe bağlı skaler `key` işlevi her öğe için bir kez değerlendirilir. |
| `unique(key=...)` | Her skaler anahtarın ilk geçtiği yeri giriş sırasına göre tutar. |
| `bisect_left(value, lo=..., hi=...)` | Artan sırada sıralanmış girdide eşit anahtarlardan önceki ekleme dizini. |
| `bisect_right(value, lo=..., hi=...)` | Artan sırada sıralanmış girdide eşit anahtarlardan sonraki ekleme dizini. |

## Dilimleme ve diziler

Bir listeyi veya `Array<T>` değerini dilimlemek için `items[start:end:step]` kullanın. Bitiş sınırı hariçtir, herhangi bir sınır atlanabilir, negatif sınırlar sondan sayar ve negatif adım geriye doğru ilerler. Varsayılan adım `1` değeridir (sıfır adım hatadır).

```ebi
let items = [0, 1, 2, 3, 4]
let middle = items[1:4]      # [1, 2, 3]
let tail = items[-2:]        # [3, 4]
let every_other = items[::2] # [0, 2, 4]
let reversed = items[::-1]   # [4, 3, 2, 1]
```

Bitişik dilimler koleksiyon depolamasını paylaşır. `Array<T>` için dilimleme ilk eksen boyunca çalışır ve kalan boyutları korur.

## Dict, Counter, ChainMap ve OrderedDict

- **`Dict`** dize anahtarları kullanır. Düzenlemek için `with_key(key, value)` ve `without_key(key)`, eksik olabilecek anahtarlar için `get(key)` (`settings.get("theme").unwrap(Data("light"))`) ve yapılandırılmamış `Data` değerini tür belirtilmiş bir değere dönüştürmek için `decode<T>` kullanın:

```ebi-demo
let settings = {"presentation": {"title": "Daily readings"}}
decode<String>(settings["presentation"]["title"])
```

- **`Counter`** bir dize listesi, bir dize (karaktere göre sayılır) veya işaretli sayımlardan oluşan bir sözlük kabul eder. `Counter.count` eksik anahtarlar için `0` döndürür; `Counter.update` ve `Counter.subtract` yeni sözlükler döndürür; `Counter.total` negatif sayımları içerir; `Counter.elements` pozitif sayıma sahip anahtarları yineler; `Counter.most_common` `{key, count}` kayıtları döndürür (eşitlik durumunda sözlük anahtar sırasını kullanır):

```ebi-demo
let counts = Counter(["blue", "red", "blue", "green", "blue", "red"])
let updated = Counter.subtract(counts, ["red", "green"])
Counter.most_common(updated, 2)
```

- **`ChainMap`** bir sözlük listesini baştan sona arar (`ChainMap.get`, `ChainMap.flatten`). Daha yüksek öncelikli bir katman eklemek için `appendleft` kullanın.
- **`OrderedDict`** ekleme sırasına göre `keys` ve `entries` tutar; bir anahtarı başa taşımak için `OrderedDict.get`, `set`, `remove` ve `move_to_end(last=false)` sunar.
