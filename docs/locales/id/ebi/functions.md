# Fungsi

Berikan fungsi parameter bertipe dan tipe kembalian, lalu panggil berdasarkan nama atau
dengan [sintaks tag XML](syntax.md#xml-tag-syntax).

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

Fungsi generik mendukung nilai bawaan parameter tipe (`<T = Data>`) dan
batasan (`<T: Numeric>`). Berikan argumen tipe sesuai urutan deklarasi
atau sebutkan namanya, seperti pada `choose<Right = String>(...)`. Argumen posisional
mendahului argumen bernama. Argumen tipe yang tidak Anda sertakan tetap dapat diinferensikan atau menggunakan
nilai bawaan yang dideklarasikan. Alias tipe generik juga menerima argumen bernama.

## Fungsi murni dan kapabilitas

Fungsi bersifat murni secara bawaan: fungsi dapat membaca argumennya, nilai `let`
luar yang tidak dapat diubah, serta fungsi pembantu murni, dan fungsi dapat mengubah variabel sementara lokal.
Membaca atau menulis status luar, menerima sinyal langsung, atau melakukan pembacaan
eksternal memerlukan kapabilitas eksplisit pada deklarasi:

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` mengizinkan parameter yang dapat diubah dan penulisan yang dapat diamati.
- `sig` mengizinkan parameter sinyal langsung dan nilai kembalian sinyal.
- `ref` mengizinkan pembacaan status luar yang dapat diubah/sinyal atau sumber daya eksternal.

Kapabilitas merupakan bagian dari tipe fungsi (seperti `fn (value: Number): Number`
atau `fn<ref> (): Number`), dan pemanggil harus mengizinkan setiap kapabilitas yang dibutuhkan oleh
fungsi yang dipanggilnya. Boolean `assert(condition, message=...)` dan kueri data baca-saja
bersifat murni.

## Parameter dan nilai kembalian sinyal

Parameter biasa mengambil sampel nilai saat ini pada waktu pemanggilan. Tandai parameter
dan tipe kembalian dengan `sig` (dan berikan fungsi kapabilitas `<sig>`) agar
nilai tetap langsung:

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

Parameter `sig` juga menerima konstanta. Tulis `: sig List<Number>` untuk mengembalikan
daftar langsung.

## Fungsi anonim

Fungsi anonim menggunakan sintaks parameter bertipe dan nilai kembalian yang sama serta menangkap
ikatan leksikal:

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## Aplikasi parsial

Berikan satu atau lebih argumen bernama ke fungsi berklausa tunggal sambil membiarkan
setidaknya satu argumen wajib tetap terbuka untuk membuat fungsi baru bagi parameter
yang tersisa. Ebi langsung memeriksa tipe argumen yang diikat. Setelah semua argumen
wajib terpenuhi, Ebi memanggil fungsi tersebut dan mengisi parameter opsional yang
tidak disertakan dengan nilai bawaannya.

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

Argumen terikat biasa diambil sampelnya saat fungsi parsial dibuat,
sedangkan parameter `sig` yang diikat tetap langsung. Fungsi parsial dapat diteruskan sebagai
argumen, dikembalikan, disimpan dalam rekaman atau daftar, atau diteruskan ke
[Shader GPU](graphics/shaders.md).

## Klausa fungsi berpenjaga

Sebuah fungsi dapat mendeklarasikan beberapa klausa disjoin yang dipilih berdasarkan literal string atau
penyempitan numerik:

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int` adalah penyempitan bilangan bulat dari `Number`. Perbandingan memerlukan satuan yang cocok
(seperti `Duration <= 1s`). Domain klausa harus dapat dibuktikan disjoin—klausa yang tumpang tindih
merupakan kesalahan kompilasi alih-alih diselesaikan berdasarkan urutan sumber.

## Dokumentasi fungsi

Letakkan baris komentar `#` atau `##` yang berurutan tepat di atas deklarasi fungsi
untuk mendokumentasikannya. Server bahasa merender ringkasan Markdown pada fitur hover,
pelengkapan otomatis, dan bantuan tanda tangan. Gunakan `@param` untuk parameter, `@returns` untuk
hasil, dan `@example` untuk contoh:

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

Tulis komentar dokumen terpisah di atas klausa overload untuk mendeskripsikan masing-masing klausa.
