# Sintaksis

## Pernyataan, blok, dan komentar

* Blok menggunakan kurung kurawal `{ ... }`. Indentasi hanya bersifat kosmetik.
* Akhiri pernyataan dengan titik koma atau baris baru pada bagian yang tidak
  dapat dilanjutkan oleh token berikutnya. Baris baru yang diawali dengan `(`
  atau `[` melanjutkan ekspresi pemanggilan atau pengindeksan; gunakan titik
  koma untuk memulai pernyataan terpisah di sana.
* Pertahankan nilai kembalian pada baris yang sama dengan `return`, atau buka
  tanda kurung pada baris tersebut untuk nilai multibaris. `return` tanpa nilai
  menghasilkan `Unit`.
* Komentar diawali dengan `#` di luar string dan berlanjut hingga akhir baris
  (warna heksadesimal harus diapit tanda kutip: `Color("#3584e4")`). Baris `#`
  atau `##` yang berurutan di atas sebuah fungsi menjadi
  [dokumentasi fungsi](functions.md#function-documentation).
* Argumen bernama dan nilai record menggunakan `=` (`wait(duration=1s)`,
  `{ field = value }`). Titik dua mendeklarasikan tipe (`name: Type`) dan
  memisahkan entri kamus (`{"key": value}`).
* Dalam tanda tangan fungsi, `?` menandai argumen opsional (`name?: String`).
* `"home" / "user"` menggabungkan segmen jalur menggunakan aturan jalur platform
  host (`"home/user"` di Unix, `home\user` di Windows).

## Kondisional

Gunakan `if ready { ... }` atau `if (ready) { ... }`, dan rangkai cabang
dengan `else if`. Gunakan `ready ? 1 : 0` untuk memilih nilai; hanya cabang
yang terpilih yang dijalankan. Kondisional bersarang seperti
`a ? 1 : b ? 2 : 3` dikelompokkan sebagai `a ? 1 : (b ? 2 : 3)`.

## Pernyataan match

Gunakan `match` untuk bercabang berdasarkan nilai string atau enum. Setiap
`case` memiliki blok, dan hanya blok yang cocok yang dijalankan. Varian enum
mengikat muatan (payload) dengan `case Variant(binding) { ... }`. Gunakan
`case _` di akhir untuk nilai lainnya; untuk `String` tanpa batasan, kasus
cadangan (fallback) wajib ada.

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

## Perulangan dan modul

* `for item in collection { ... }` dan `repeat count { ... }` menjalankan
  perulangan persiapan terbatas. Rekursi ditolak.
* `import` menyelesaikan modul secara relatif terhadap modul saat ini dan
  memeriksa adanya siklus. Modul yang diimpor tidak pernah memutar animasi
  secara otomatis.

## Sintaksis tag XML

Tag XML memanggil fungsi apa pun—baik [elemen](elements.md) bawaan maupun
[fungsi](functions.md) yang didefinisikan pengguna—dengan argumen bernama.
Fungsi tersebut dapat mengembalikan tipe apa pun.

```ebi-demo
fn badge(numeric: Number, mode: "short" | "long", label: String, active: Bool): String {
    return "{label} {numeric} {mode} {active}"
}

<badge numeric-1 mode-short label="Take" active />
```

* `active` saja memberikan `true`; menghilangkan argumen `Bool` memberikan
  `false`. Gunakan `active={expression}` untuk nilai terhitung.
* Argumen numerik dapat menggunakan `numeric-1`, `numeric--1` untuk nilai
  negatif, atau satuan seperti `width-24pt`.
* Pilihan gabungan literal string dapat menggunakan `mode-short`. Untuk
  `String` tanpa batasan, tulis `label="Take"`.
* Utilitas gaya memetakan ke nama parameter yang sama—misalnya, `w-24`
  memberikan argumen `width` dalam satuan poin.

Konten bersarang di antara tag diteruskan sebagai daftar `children`. Teks biasa
dalam daftar elemen menjadi elemen `Text`; bungkus ekspresi string dalam kurung
kurawal (`{"hello"}`) untuk meneruskan nilai `String`. Fungsi generik
menyimpulkan argumen tipe dari argumen dan elemen anak, atau menerima argumen
tipe eksplisit pada tag:

```ebi-demo
fn collect<T>(children: List<T>): List<T> { return children }
fn identity<T>(value: T): T { return value }

<collect>
    <identity<Number> value-3 />
    {4}
</collect>
```

Fungsi anak sebaris (inline) dapat mengembalikan elemen tetap dengan properti
yang dianimasikan. Teruskan nilai tersebut sebagai parameter `sig` dan gunakan
pada properti elemen anak.
