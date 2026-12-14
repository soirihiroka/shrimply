# Teks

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

Panel terus menyempit dan melebar seiring perubahan aturan pemenggalan baris. Perhatikan spasi setelah *First*, pemisah baris sebelum *Second*, dan tempat kata yang panjang terpotong.

Tanda kutip tiga mempertahankan pemisah baris dan spasi. Panggil `.trim()` untuk menghapus spasi putih dari kedua ujung string. Gunakan `r"""` saat Anda ingin tanda kurung kurawal diperlakukan sebagai teks literal.

## Pilih aturan pemenggalan baris

`Text` dimulai dengan `whitespace-normal`. Terapkan utilitas pada teks atau `Box` induknya, atau ikat `white_space={mode}` untuk mengubah aturan selama animasi.

| Utilitas | Spasi dan tab | Pemisah baris eksplisit | Memenggal di tepi kotak |
| --- | --- | --- | --- |
| `whitespace-normal` | Ringkas | Ringkas | Ya |
| `whitespace-pre-wrap` | Pertahankan | Pertahankan | Ya |
| `whitespace-pre-line` | Ringkas | Pertahankan | Ya |
| `whitespace-nowrap` | Ringkas | Ringkas | Tidak |
| `whitespace-pre` | Pertahankan | Pertahankan | Tidak |

Gunakan `wrap-anywhere` atau `wrap-break-word` untuk memotong kata panjang yang akan meluap dari lebar tetap. Untuk memangkas luapan tersebut, gunakan `overflow-x-hidden`. [Kode](../code.md) secara baku menggunakan `whitespace-pre` dan mempertahankan nomor baris sumber saat suatu baris terpenggal.

## Pilih fon

Atur `font_size={24pt}` dan `font={Font(["sans-serif"])}` untuk memilih keluarga fon dan ukurannya.

Atur `font_weight={650}` untuk teks yang lebih tebal. Ketebalan berkisar antara 1 hingga 1000 dan nilai bakunya adalah 400. Fon variabel dapat menggunakan ketebalan di antara gaya-gaya bernamanya.
