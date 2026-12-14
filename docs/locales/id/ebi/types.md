# Tipe Data

Tipe bawaan mencakup `Number`, `Bool`, `String`, `Color`, satuan numerik,
`Fraction`, `Element`, `Font`, `Random`, `Option<T>`, `List<T, N>`, `Array<T>`,
`Dict`, `Data`, `DataFrame`, `Curve`, `Texture`, record, enum, dan literal
union.

API terperinci untuk tipe majemuk dan tipe domain:

- [Koleksi](types/collections.md) — `List<T, N>`, pengirisan (slicing), `Array<T>`, `Dict`, `Counter`, `ChainMap`, dan `OrderedDict`
- [DataFrame dan SQL](types/dataframes-and-sql.md) — `DataFrame`, `Series`, dan kueri SQL bertipe `query<T>`
- [Warna](types/colors.md) — ruang warna, pencampuran, penyesuaian perseptual, dan konversi
- [Kurva](types/curves.md) — kurva keyframe dan jalur geometris
- [Tekstur](types/textures.md) — pembuatan `Texture`, filter, masker, dan pengomposisian

## Angka, satuan, dan matematika eksak

- **Aritmetika eksak:** angka dan waktu menggunakan aritmetika rasional
  terperiksa sehingga linimasa tidak pernah mengakumulasi penyimpangan titik
  mengambang (floating-point). `Fraction(num, den)` menyediakan `.numerator`
  dan `.denominator`.
- **Durasi:** `0.5s`, `250ms`, `7m`, `4m1s`, `1s250ms` (satuan majemuk dalam
  urutan menurun `m`, `s`, `ms`).
- **Tata letak dan sudut:** `pt`, `px` (`96px == 72pt`), `%`, `deg`. Satuan yang
  tidak cocok akan gagal secara eksplisit.
- **Vektor dan matriks:** `List` numerik mendukung aritmetika per elemen
  (pointwise), `dot`, `norm`, `cross`, dan `concat(a, b)`. Daftar bersarang
  row-major (`List<List<Number, 3>, 2>`) mendukung matriks `*`, `transpose`,
  dan `inverse` (hingga 64×64).

### Cast dan konversi skalar

Pemanggilan fungsi mencoba pencocokan tipe persis terlebih dahulu, lalu
mengizinkan satu cast skalar yang didukung per argumen (misalnya, meneruskan
`"1.5"` ke parameter `Number`). String yang tidak valid gagal dengan galat
konversi.

- `Duration` dikonversi ke detik eksak saat diteruskan ke parameter `Number`,
  dikembalikan dari ekspresi `Number`, atau dicampur dalam
  aritmetika/perbandingan seperti `2 + 500ms` atau `500ms < 1`. Menskalakan
  durasi dengan angka menghasilkan `Duration`; membagi dua durasi menghasilkan
  rasio tanpa satuan.
- `Number` yang diteruskan ke parameter `Duration` ditafsirkan sebagai detik
  (`wait(0.5)` menunggu `500ms`).
- Meneruskan `Number` atau `Duration` ke parameter `String` memformatnya seperti
  `str(value)` (pemformatan durasi baku menggunakan detik dan milidetik
  seperti `"1s500ms"`, atau pecahan eksak seperti `"1/3s"`). Ketika dua klausa
  memerlukan jumlah cast yang sama, Ebi lebih memilih konversi string yang
  lebih sedikit.

Konstruktor dan pengurai (parser) eksplisit:

- `float(value)` — mengurai string desimal atau durasi dan mengonversi durasi
  ke detik.
- `int(value)` — mengurai string bilangan bulat atau durasi, memotong angka
  mendekati nol, dan mengonversi boolean menjadi `0` atau `1`.
- `bool(value)` — mengonversi angka nol/tak nol dan string `"false"`/`"true"`.
- `Duration(value)` — mengonversi detik atau mengurai string bersatuan seperti
  `"1s500ms"`.
- `try_int`, `try_float`, `try_bool`, `try_duration` — mengembalikan
  `Option<T>` ketika penguraian mungkin gagal.
- `str(value, format=...)` — memformat nilai apa pun sebagai teks.

## String dan pemformatan

String biasa melakukan interpolasi ekspresi dan spesifikasi format bergaya
Python tanpa awalan `f`. String mentah `r"..."` mempertahankan kurung kurawal
secara harfiah sambil tetap mempertahankan escape standar (`\n`, `\"`). Kurung
kurawal ganda menulis kurung kurawal harfiah. Tanda kutip rangkap tiga
(`"""..."""` / `'''...'''`) mempertahankan teks multibaris.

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

`str(value, format="08b")` menggunakan pemformat yang sama (`b`, `o`, `x`, `X`,
`d`, `c`, `f`, `F`, `e`, `E`, `g`, `G`, `%`, `conversion="s"|"r"|"a"`, perataan,
pengisi, tanda, dan presisi; lokal `n` ditolak).

Metode string beroperasi pada nilai skalar Unicode: `len()` (atau `len(text)`),
`trim()`, `split(separator)` (pemisah tak kosong, mempertahankan bagian
kosong), `replace(from, to)`, serta `pad_start` / `pad_end` /
`pad_center(width, fill?)` (pengisi karakter tunggal, secara baku berupa spasi).

## Record, enum, option, dan union

Tipe record bersifat struktural dan disusun dengan `&` dan `-`:

```ebi
type RunInfo = { run: String, n: Number }
type Measurements = { x: Number, y: Number }
type Sample = RunInfo & Measurements
type Coordinates = Sample - RunInfo
```

- **Enum** mendukung muatan (payload) dan [`match`](syntax.md#match-statements)
  yang menyeluruh (exhaustive).
- **`Option<T>`** merepresentasikan nilai opsional (`Some` / `None`). Gunakan
  `option.unwrap(default)` untuk mengekstrak nilai atau kembali ke nilai baku.
- **Union literal string** mendefinisikan himpunan pilihan tertutup dan dapat
  diberi nama dengan `type`:

```ebi-demo
type Variant = "before" | "after"
fn select_variant(variant: Variant): Variant { return variant }
select_variant("before")
```

Pustaka standar menyediakan `Easing` dan `EditAnimation`, dan Anda dapat
mendefinisikan alias yang lebih sempit seperti
`type AnimationType = "type" | "morph"`.

## Nilai acak

`Random(seed=42)` membuat sumber acak deterministik (seed secara baku bernilai
`0`). Seed dan indeks sampel adalah bilangan bulat 64-bit nonnegatif. Setiap
metode menerima indeks sampel eksplisit, sehingga pengambilan sampel dalam
urutan apa pun menghasilkan hasil yang identik:

```ebi-demo
let rng = Random(seed = 42)
let x = rng.number(0, min = -40%, max = 40%)
let count = rng.integer(1, min = 1, max = 5)
let visible = rng.chance(2, probability = 0.75)
let direction = rng.choose(3, [-1, 1])
{x=x, count=count, visible=visible, direction=direction}
```

`number` dan `integer` menyertakan `min` dan mengecualikan `max`. Tanpa batas,
`number` mengambil sampel dalam `[0, 1)`; teruskan batas satuan yang cocok
untuk mengambil sampel persentase, durasi, atau sudut secara langsung. `integer`
memerlukan kedua batas, `chance` menerima probabilitas dalam `[0, 1]`, dan
`choose` memilih satu item dari daftar atau larik yang tidak kosong.
