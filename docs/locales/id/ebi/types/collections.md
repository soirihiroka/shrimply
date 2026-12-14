# Koleksi

Daftar dan kamus bersifat persisten dan berbagi penyimpanan antar-snapshot: setiap perubahan mengembalikan nilai baru sementara referensi yang ada mempertahankan isinya sebelumnya.

`value.len()` dan `len(value)` bekerja secara bergantian pada string, daftar, array, kamus, objek/array data, DataFrame, dan seri. Pencarian juga menggunakan sintaks penerima (*receiver*), seperti `items.get(0)` dan `data.keys()`.

## Panjang daftar dalam tipe

`List<T, N>` mendeskripsikan daftar yang berisi tepat `N` elemen. Menghilangkan `N` atau menulis `_` membiarkan panjangnya tidak ditentukan:

```ebi
let values = [1, 2, 3]                 # List<Number, 3>
let triple: List<Number, 3> = values
let arbitrary: List<Number> = values
let also_arbitrary: List<Number, _> = values
type Pair<T> = List<T, 2>
```

Pemeriksa tipe memberlakukan panjang yang diketahui di seluruh penetapan (*assignment*), pemanggilan, nilai kembalian, dan pembacaan bertipe. `map`, `scan`, `sort`, dan `reverse` mempertahankan panjang; `zip` mengambil panjang yang lebih pendek; `concat` menjumlahkan panjang.

## Operasi daftar

Metode daftar mengembalikan daftar baru yang bersifat imutabel dan menerima callback bernama, generik, berpenjaga (*guarded*), atau anonim. Sebagai contoh, `[1, 2].append(3).len()` menghasilkan `3`.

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

| Metode | Perilaku |
| --- | --- |
| `append(v)` / `appendleft(v)` / `pop()` / `popleft()` | Penyuntingan bergaya *deque* di kedua ujung daftar. |
| `get(index)` / `replace_at(index, value)` | Pembacaan aman (`Option`) atau penggantian elemen secara imutabel. |
| `map(callback)` / `flat_map(callback)` | Mengubah setiap item; `flat_map` menggabungkan daftar yang dikembalikan. |
| `filter(callback)` | Mempertahankan item yang predikatnya mengembalikan `true`. |
| `reduce(callback)` | Menggabungkan mulai dari item pertama (gagal pada daftar kosong). |
| `fold(initial, callback)` | Menggabungkan dari nilai awal eksplisit. |
| `scan(initial, callback)` | Mengembalikan akumulator setelah setiap item (mempertahankan panjang). |
| `any` / `all` / `find` / `position` | Predikat *short-circuiting* (`find` dan `position` mengembalikan `Option`). |
| `enumerate()` / `zip(other)` | Mengembalikan rekaman `{index, value}` atau `{left, right}` (`zip` berhenti pada daftar yang lebih pendek). |
| `take(count)` / `drop(count)` / `slice(start=..., end=..., step=...)` | Memilih subdaftar menggunakan aturan yang sama dengan sintaks pemotongan (*slice*). |
| `reverse()` | Membalikkan urutan tanpa memutasi sumber. |
| `sort(key=..., reverse=false)` | Pengurutan stabil; fungsi skalar opsional `key` dievaluasi sekali per item. |
| `unique(key=...)` | Mempertahankan kemunculan pertama setiap kunci skalar sesuai urutan masukan. |
| `bisect_left(value, lo=..., hi=...)` | Indeks penyisipan sebelum kunci yang sama dalam masukan terurut menaik. |
| `bisect_right(value, lo=..., hi=...)` | Indeks penyisipan setelah kunci yang sama dalam masukan terurut menaik. |

## Pemotongan dan array

Gunakan `items[start:end:step]` untuk memotong daftar atau `Array<T>`. Batas akhir bersifat eksklusif, batas mana pun dapat dihilangkan, batas negatif dihitung dari akhir, dan langkah negatif berjalan mundur. Langkah bawaannya adalah `1` (langkah nol menghasilkan galat).

```ebi
let items = [0, 1, 2, 3, 4]
let middle = items[1:4]      # [1, 2, 3]
let tail = items[-2:]        # [3, 4]
let every_other = items[::2] # [0, 2, 4]
let reversed = items[::-1]   # [4, 3, 2, 1]
```

Potongan yang berurutan berbagi penyimpanan koleksi. Untuk `Array<T>`, pemotongan beroperasi di sepanjang sumbu pertama dan mempertahankan dimensi yang tersisa.

## Dict, Counter, ChainMap, dan OrderedDict

- **`Dict`** menggunakan kunci string. Gunakan `with_key(key, value)` dan `without_key(key)` untuk mengubahnya, `get(key)` untuk kunci yang mungkin tidak ada (`settings.get("theme").unwrap(Data("light"))`), dan `decode<T>` untuk mengonversi `Data` tak terstruktur menjadi nilai bertipe:

```ebi-demo
let settings = {"presentation": {"title": "Daily readings"}}
decode<String>(settings["presentation"]["title"])
```

- **`Counter`** menerima daftar string, sebuah string (dihitung per karakter), atau kamus berisi hitungan bertanda. `Counter.count` mengembalikan `0` untuk kunci yang hilang; `Counter.update` dan `Counter.subtract` mengembalikan kamus baru; `Counter.total` menyertakan hitungan negatif; `Counter.elements` mengulang kunci dengan hitungan positif; `Counter.most_common` mengembalikan rekaman `{key, count}` (menyelesaikan seri berdasarkan urutan kunci kamus):

```ebi-demo
let counts = Counter(["blue", "red", "blue", "green", "blue", "red"])
let updated = Counter.subtract(counts, ["red", "green"])
Counter.most_common(updated, 2)
```

- **`ChainMap`** mencari daftar kamus dari awal hingga akhir (`ChainMap.get`, `ChainMap.flatten`). Gunakan `appendleft` untuk menambahkan lapisan berprioritas lebih tinggi.
- **`OrderedDict`** mempertahankan `keys` dan `entries` sesuai urutan penyisipan, dengan `OrderedDict.get`, `set`, `remove`, dan `move_to_end(last=false)` untuk memindahkan kunci ke bagian depan.
