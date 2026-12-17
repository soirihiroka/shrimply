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


Teruskan kode sebaris sebagai isi XML literal atau `code={source}` dengan `lang="..."`, atau muat berkas relatif terhadap adegan menggunakan `src="file.py"`. Dimensi tetap memungkinkan Anda [menggulir](layout.md#overflow-and-scrolling) atau [membungkus baris panjang](layout/text.md#wrapping-and-whitespace); lihat [Teks dan Fon](layout/text.md#text-editing-and-cursors) untuk opsi `TextCursor`.

Bahasa bawaan: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON, Bash, TOML, YAML, SQL, dan teks biasa.

## Patch dan penyuntingan

```ebi-signature
code.edit(text?: String, font?: Font, animation: "morph" | "type" = "morph"): Animation
code.patch(patch?: String, src?: String, animation: "morph" | "type" = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: "morph" | "type" = "morph",
               file?: String): Animation
```

- Ganti seluruh blok (`code.edit`), rentang terpilih (`selection.edit`), atau terapkan diff terpadu (`code.patch`, meneruskan `src="..."` untuk membaca dari disk dan `file="..."` untuk diff multi-berkas).
- `"type"` menghapus mundur hingga perbedaan pertama lalu mengetik penggantinya; `"morph"` memindahkan token yang tetap ada dan memudarkan silang teks yang ditambah atau dihapus.
- `edit` memiliki durasi bawaan `0s`; `patch` memiliki durasi bawaan `300ms` dengan `ease="spring"`.

## Memilih rentang

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` memerlukan kecocokan unik (`occurrence` menghilangkan ambiguitas); `ranges` mengembalikan semua kecocokan. Baris, kolom, karakter, dan kemunculan berbasis 1 (`end_line` bersifat inklusif). Kueri ulang rentang setelah menerapkan `patch`.

| Pemilih | Kecocokan |
| --- | --- |
| `name="WorkQueue.push"` | Deklarasi berdasarkan nama berkualifikasi atau nama pendek unik. |
| `level=2` | Kedalaman pohon sintaksis. |
| `line=24, end_line=28` | Interval baris inklusif. |
| `line=24, column=8, length=5` | Rentang di dalam sebuah baris. |
| `character=120, length=8` | Offset karakter global dan panjangnya. |
| `regex=r"return [0-9]+", occurrence=2` | Kecocokan ekspresi reguler. |
| `within=code.range(name="WorkQueue")` | Membatasi pemilih lain pada rentang luar. |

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

- `fold` dan `unfold` memiliki durasi bawaan `100ms` (menargetkan cakupan terdalam yang memuat `selection`).
- `CodeStyle` mengatur `fill`, `background`, `opacity`, `bold`, `italic`, `underline`, dan `strike`; `CodeTheme` mengonfigurasi aturan tangkapan, warna `selection`, `selection_radius`, dan `inactive_opacity`; `CodeSpan` menimpa rentang eksplisit.
- `code.select()` menghapus sorotan; `code.style(spans=[])` menghapus timpaan span.
