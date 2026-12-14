# Kode

```ebi-demo-open
type PreviewEdit = "type" | "morph"
let effect: PreviewEdit = "type"
let pattern = r"0[0-9]"
let replacement = "04"
mut row = 1
mut column = 1
mut cursor_shape: "block" | "bar" = "block"
sig cursors: List<TextCursor> = [TextCursor(row, column, shape=cursor_shape)]
fn highlight(radius: Length): CodeTheme {
    return CodeTheme(selection=Color("#3584e470"), inactive_opacity=0.65, selection_radius=radius)
}

let view = <Code lang="python" width={84%} h-134 font_size={13pt} line_height={18pt}
    theme={highlight(0pt)} cursors={cursors} line_numbers={true} scope_indicators={true}
    position={[0pt, -14pt]} x_align={Align.Center} y_align={Align.Center}>
    def summarize(items):
        total = sum(items)
        return f"{total:02}"

    def report(items):
        label = summarize(items)
        return f"Total: {label}"
</Code>
let command_hint = <Text font={Font(["monospace"])} font_size={14pt} fill="blue2"
    position={[0pt, 81pt]} x_align={Align.Center} y_align={Align.Center}>NORMAL</Text>
view
command_hint
wait(450ms)
command_hint.edit("3Gf0v")
row = 3
column = 21
view.range(regex="0", within=view.range(name="summarize")).select(duration=250ms, ease="smooth")
wait(350ms)
command_hint.edit("l")
column = 22
view.range(regex=pattern).select(duration=250ms, ease="smooth")
view.style(theme=highlight(2pt), duration=500ms, ease="smooth")
wait(400ms)
command_hint.edit("<Esc>")
view.select(duration=200ms)
command_hint.edit(":%s/" + pattern + "/" + replacement + "/")
view.range(regex=pattern).select(duration=250ms, ease="smooth")
wait(650ms)
cursor_shape = "bar"
view.range(regex=pattern).edit(code=replacement, duration=750ms, animation=effect)
wait(400ms)
cursor_shape = "block"
command_hint.edit("ggzc")
row = 1
column = 1
view.range(name="summarize").fold(duration=150ms, ease="smooth")
wait(650ms)
command_hint.edit("zo")
view.range(name="summarize").unfold(duration=150ms, ease="smooth")
wait(900ms)
```

Pratinjau mengikuti urutan penyuntingan Vim. `v` memulai seleksi per karakter,
`l` memperluasnya, `:%s` mengganti kecocokan regex, serta `zc` dan `zo` menutup dan membuka
lipatan `summarize`. Ubah `replacement` atau coba `effect = "morph"` pada kode sumber.

Beri sumber sebaris atribut `lang` dan teruskan sebagai `code={source}` atau sebagai isi XML
literal. Gunakan `src="file.py"` untuk memuat berkas secara relatif terhadap sumber adegan.
Dimensi tetap memungkinkan Anda [menggulir](elements/box.md#scrolling) atau [membungkus baris panjang](elements/text.md).

`Code` secara bawaan menggunakan fon monospace. `Text` secara bawaan menggunakan fon sans-serif.

Keduanya menerima daftar kursor. Baris dan kolom dimulai dari 1. Kursor `"bar"`
menandai titik penyisipan. Kursor `"block"` secara bawaan mencakup karakter berikutnya.
Atur `color`, `width`, atau `radius` untuk menyesuaikan kedua bentuk tersebut.

```ebi
<Text cursors={[
    TextCursor(1, 1, shape="block", color=Color("#62a0ea66")),
    TextCursor(1, 6, width=2pt, radius=1pt),
]}>Ready</Text>
```

## Patch dan penyuntingan

`CodeStyle`, `CodeTheme`, dan `CodeSpan` menamai rekaman yang dikembalikan oleh
konstruktor bernama sama. `Text.edit` dan `Code.edit` secara bawaan berdurasi `0s`.
Pelipatan dan pembukaan lipatan secara bawaan berdurasi `100ms`. Metode berwaktu lainnya secara bawaan berdurasi `300ms`.
Atur `ease` untuk mengubah ritme
penyuntingan berwaktu. Nilai bawaannya adalah `"spring"`.

```ebi-signature
view.edit(text?: String, font?: Font, animation: EditAnimation = "morph"): Animation
code.patch(patch?: String, src?: String, animation: EditAnimation = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: EditAnimation = "morph",
               file?: String): Animation
```

Gunakan `edit(text, font=...)` pada `Text` atau `Code` untuk mengganti
kontennya di linimasa. Gunakan `edit(font=...)` untuk mengubah fon dan mempertahankan
teks saat ini. Untuk teks yang digerakkan oleh sinyal, ikat fon ke sinyal untuk mengubahnya
seiring waktu. `Code` menyorot penggantinya dalam bahasanya saat ini.
Gunakan `selection.edit(code=...)` untuk mengganti rentang sumber, atau teruskan
string unified diff ke `code.patch(patch=...)`. Kedua metode tersebut menerima
berkas pengganti atau patch melalui `src=...` sebagai pengganti konten sebaris.
Tentukan `file` saat diff berisi perubahan untuk beberapa berkas.

* `type` mempertahankan awalan bersama dari bagian yang berubah, menghapus mundur ke perbedaan pertama, lalu mengetikkan penggantinya.
* `morph` memindahkan teks yang bertahan dan memudarkan karakter yang masuk atau keluar.

`EditAnimation` adalah `"type" | "morph"`. Metode berwaktu menerima `Easing` seperti `"linear"` atau `"smooth"`.

## Memilih rentang

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` memerlukan pemilih dan satu kecocokan unik. `ranges` mengembalikan semua kecocokan,
yang mungkin kosong; `occurrence` hanya tersedia pada `range`.

| Pemilih | Arti |
| --- | --- |
| `name="WorkQueue.push"` | Nama deklarasi berkualifikasi; nama polos yang unik juga dapat digunakan. |
| `level=2` | Kedalaman sintaks. |
| `line=24, end_line=28` | Interval baris sumber. |
| `line=24, column=8, length=5` | Teks di dalam baris sumber. |
| `character=120, length=8` | Teks pada offset karakter global. |
| `regex="return [0-9]+", occurrence=2` | Kecocokan regex; gunakan string mentah untuk kurung kurawal regex. |
| `within=code.range(name="WorkQueue")` | Membatasi pemilih lain ke interval ini. |

Baris, kolom, karakter, dan kemunculan dimulai dari 1. Pemilih `end_line`
menyertakan baris tersebut; titik akhir `CodeRange` yang dikembalikan bersifat eksklusif.
Rentang terikat termasuk dalam satu tampilan/revisi. Lakukan kueri lagi setelah patch; rantai
sebaris diselesaikan saat animasinya ditempatkan.

## Melipat dan menata gaya

```ebi-demo-open
let alternate: "fade" | "morph" = "fade"
let view = <Code lang="python" width={86%} h-114 font_size={12pt}
    line_numbers={true} scope_indicators={true}
    x_align={Align.Center} y_align={Align.Center}>
    def total(x, y):
        result = x + y
        return result

    print(total(2, 3))
</Code>
let scope = view.range(name="total")
view
wait(500ms)
scope.fold(duration=300ms, ease="linear")
wait(400ms)
scope.unfold(duration=300ms, ease="linear")
wait(500ms)
scope.fold(animation=alternate, duration=300ms, ease="linear")
wait(400ms)
scope.unfold(animation=alternate, duration=300ms, ease="linear")
wait(500ms)
```

Pelipatan dan pembukaan lipatan pertama menggunakan `"collapse"` dan `"expand"` secara bawaan. Tinggi tampak
isi berubah saat baris di bawahnya bergerak. Pasangan kedua menggunakan `"fade"`
untuk melakukan crossfade tata letak. Coba `alternate = "morph"` untuk memindahkan teks yang bertahan dan
memudarkan bagian yang berubah.

```ebi-signature
selection.fold(animation: "collapse" | "morph" | "fade" = "collapse"): Animation
selection.unfold(animation: "expand" | "morph" | "fade" = "expand"): Animation
selection.select(): Animation
selection.scroll_to(align: "nearest" | "start" | "center" | "end" = "nearest"): Animation
selection.style(style: CodeStyle): Animation
code.select(ranges?: List<CodeRange>): Animation
code.style(spans?: List<CodeSpan>, theme?: CodeTheme,
           line_numbers?: Bool, scope_indicators?: Bool): Animation
```

Pelipatan memengaruhi satu cakupan secara independen. Seleksi baris atau regex memilih
cakupan terdalam yang melingkupinya. Opsi animasi yang sama bekerja dengan
`code.fold(range=selection)` dan `code.unfold(range=selection)`.

`CodeStyle` menerima fill, background, opacity, bold, italic, underline, dan
strike; `CodeTheme` menerapkan aturan tangkapan bernama, dan `CodeSpan` menimpa
rentang sumber eksplisit. Span yang lebih akhir menang. `code.select()` menghapus seleksi;
`code.style(spans=[])` menghapus penimpaan span.

Atur `selection` pada `CodeTheme` untuk mengontrol warna sorotan dan alpha,
serta `selection_radius` untuk mengontrol radius sudutnya. Gunakan
`code.style(theme=..., duration=...)` untuk menganimasikan salah satu perubahan saat suatu rentang
dipilih. Atur `inactive_opacity=1` untuk menjaga kode di sekitarnya pada opasitas penuh.

Nomor baris dan indikator cakupan secara bawaan disembunyikan. Animasikan keduanya dengan
`code.style(line_numbers=true, scope_indicators=true)`. Chevron cakupan berputar
mengikuti pelipatan. Properti yang dimiliki sinyal harus diubah melalui inputnya,
bukan melalui penulis gaya/patch kedua.

Bahasa bawaan: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON,
Bash, TOML, YAML, SQL, dan teks biasa. Kode tidak valid yang ditampilkan tetap terlihat
dengan diagnostik sintaks.
