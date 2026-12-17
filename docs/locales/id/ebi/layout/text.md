# Teks

`Text` merender tipografi multibaris bergaya yang ikut serta dalam [tata letak Box](../layout.md) serta mendukung penyuntingan konten beranimasi, pergantian fon, dan kursor yang terlihat.

```ebi-demo-open
let sample = """
First   line.
Second line with several words.
AnExtraordinarilyLongWord
""".trim()

mut mode: "normal" | "pre-wrap" | "nowrap" | "pre-line" = "normal"
mut breaking: "normal" | "anywhere" = "normal"
mut panel_width = 300pt
let heading = <Text font_size={20pt} fill="blue2" position={[0pt,-90pt]}>{mode} · {breaking}</Text>
let panel = <Box width={panel_width} height={145pt} p-16 rounded-lg bg-card_bg_dark
    white_space={mode} overflow_wrap={breaking} overflow-x-hidden
    x_align={Align.Center} y_align={Align.Center}>
    <Text font_size={18pt} text={sample} />
</Box>
panel
heading

let resize = <Animation flow="sequence">
    {animate(panel_width, to=185pt, duration=1.4s, ease="smootherstep")}
    {animate(panel_width, to=300pt, duration=1.4s, ease="smootherstep")}
</Animation>

<Animation>
    {resize.repeat(3)}
    <Animation flow="sequence">
        {wait(800ms)}
        {animate(mode, to="pre-wrap", duration=0s)}
        {wait(1.6s)}
        {animate(breaking, to="anywhere", duration=0s)}
        {wait(1.2s)}
        {animate(mode, to="nowrap", duration=0s)}
        {wait(1.3s)}
        {animate(mode, to="pre-line", duration=0s)}
        {wait(1.5s)}
        {animate(mode, to="normal", duration=0s)}
        {animate(breaking, to="normal", duration=0s)}
    </Animation>
</Animation>
```


## Pemenggalan baris dan spasi putih

`Text` menggunakan `whitespace-normal` secara bawaan (sedangkan [Kode](../code.md) menggunakan `whitespace-pre`). Terapkan utilitas langsung ke `Text`, warisi dari `Box` pembungkus, atau ikat `white_space={mode}` untuk beralih secara dinamis:

| Utilitas | Spasi dan tab | Pemisah baris eksplisit | Memenggal di tepi kotak |
| --- | --- | --- | --- |
| `whitespace-normal` | Ringkas | Ringkas | Ya |
| `whitespace-pre-wrap` | Pertahankan | Pertahankan | Ya |
| `whitespace-pre-line` | Ringkas | Pertahankan | Ya |
| `whitespace-nowrap` | Ringkas | Ringkas | Tidak |
| `whitespace-pre` | Pertahankan | Pertahankan | Tidak |

Tambahkan `wrap-anywhere` atau `wrap-break-word` (`overflow_wrap`) untuk memotong token panjang yang melebihi lebar tetap, serta `overflow-x-hidden` untuk memotong luapan horizontal.

## Fon dan ketebalan

- `Font(["Bricolage Grotesque", "sans-serif"])` menentukan tumpukan cadangan berurutan dari fon terpasang, fon bawaan, Google Fonts jarak jauh, atau jalur berkas fon relatif. `Text` secara bawaan menggunakan `Font(["sans-serif"])`; [Kode](../code.md) secara bawaan menggunakan `Font(["monospace"])`.
- Atur `font_size={24pt}` (atau `text-sm`, `text-base`, `text-lg`, `text-xl`, `title`) dan `font_weight={650}` (`1` hingga `1000`, bawaan `400`; fon variabel menginterpolasi ketebalan antara secara halus).
- Atur `fill="light1"`, `text-blue2`, atau [gradien linear](../graphics.md#linear-gradients).

## Penyuntingan teks dan kursor

Gunakan `.edit(...)` untuk mengganti string atau `Font` elemen `Text` di lini masa, dan sertakan nilai `TextCursor` untuk menampilkan satu atau lebih kursor `(row, column)` berbasis 1:

```ebi-demo-open
let line = <Text font_size={28pt} font_weight={650} fill="light1"
    x_align={Align.Center} y_align={Align.Center}>Draft cut</Text>
line
wait(450ms)
line.edit("Draft timeline", animation="type", duration=650ms)
wait(450ms)
line.edit("Final timeline", animation="morph", duration=650ms)
wait(500ms)
```

```ebi-signature
text.edit(
    text?: String,
    font?: Font,
    animation: "morph" | "type" = "morph",
    duration: Duration = 0s,
    ease: Easing = "spring"
): Animation

TextCursor(
    row: Number,
    column: Number,
    shape: "bar" | "block" = "bar",
    color?: Color,
    width?: Length,
    radius?: Length
): TextCursor
```

- `"type"` mempertahankan awalan yang sama, menghapus mundur hingga perbedaan pertama, lalu mengetik karakter baru.
- `"morph"` memindahkan karakter yang tetap ada ke posisi barunya sambil memudarkan karakter yang ditambahkan dan dihapus.
- Panggil `line.edit(font=new_font)` tanpa `text` untuk mengganti fon di tempat (atau ikat `font={sig_font}` bila teks itu sendiri digerakkan oleh sinyal).
- Teruskan `cursors=[TextCursor(1, 1, shape="block", color=Color("#62a0ea66"))]` pada `Text` atau [Kode](../code.md) (`"bar"` menandai titik sisip; `"block"` menutupi sel karakter).
