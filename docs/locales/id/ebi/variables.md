# Variabel

```ebi-demo-open
mut level = 0.25
let track_width = 252pt
sig bar_width = track_width * level
sig diameter = 32pt + 88pt * level
sig angle = 180deg * level

<Box flex-col items-center gap-12 x_align={Align.Center} y_align={Align.Center}>
    <Box width={track_width} h-120>
        <Box absolute width={diameter} height={diameter} rounded-full bg-green3
            position={[-25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
        <Box absolute w-84 h-54 rounded-6 bg-orange2 rotation={angle}
            position={[25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
    </Box>
    <Text font_size={36pt} font_weight={650} fill="light1">{level:.0%}</Text>
    <Box width={track_width} h-8 rounded-full bg-dark3>
        <Box absolute width={bar_width} h-full rounded-full bg-blue3
            x_align={Align.Start} y_align={Align.Center} />
    </Box>
</Box>

animate(level, to=0.9, duration=1.4s, ease="smootherstep")
animate(level, to=0.25, duration=1.4s, ease="smootherstep")
```


## Binding dan reaktivitas

Ebi memiliki tiga bentuk binding:

- `let` menangkap cuplikan imutabel dari sebuah nilai sebagaimana adanya saat ini.
- `mut` membuat input mutabel yang dapat Anda tetapkan ulang atau kendalikan dengan `animate(...)`.
- `sig` mendefinisikan sinyal reaktif yang diturunkan dari input lain dan diperbarui secara otomatis setiap kali input tersebut berubah.

Nama standar dilindungi, dan membayangi binding yang melingkupinya adalah sebuah kesalahan.

Atribut elemen mempertahankan ekspresi langsung. Gunakan `let saved = level` saat Anda memerlukan cuplikan alih-alih dependensi langsung. Ekspresi sinyal harus murni, dan dua animasi tidak dapat menulis ke input `mut` yang sama pada saat bersamaan.

Untuk meneruskan dan mengembalikan sinyal langsung dalam fungsi, lihat [Parameter dan nilai kembali sinyal](functions.md#signal-parameters-and-returns). Untuk animasi sinyal berbasis keyframe, lihat [Kurva](types/curves.md).

## Input terefleksi

`reflect(default, key=..., label=...)` mengekspos input runtime bertipe di cakupan modul sehingga nilainya dapat disesuaikan di inspektor Shrimply, playground peramban, atau [CLI](cli.md#reflected-input-overrides):

```ebi-demo
let title = reflect("Opening titles")
let accent = reflect(Color("blue3"), key="palette.accent", label="Accent Color")
let max_lines: Option<Number> = reflect(None)
let opacity: Percent<0%, 100%, 5%> = reflect(50%)
let style = { fill=reflect(Color("light1")), radius=reflect(12pt) }
{title=title, colors=[accent, style.fill], max_lines=max_lines, opacity=opacity, style=style}
```


### Tipe numerik dan satuan terbatas

`Percent<0%, 100%, 5%>` mendeklarasikan minimum inklusif, maksimum inklusif, dan langkah kontrol inspektor secara berurutan. Ketiga argumen menggunakan satuan tipe dasar—misalnya, `Number<0.25, 3, 0.05>` untuk kecepatan pemutaran atau `Duration<0s, 2s, 50ms>` untuk jeda. Nilai eksplisit seperti `53%` tetap valid di dalam batas, dan Ebi memeriksa batas baik pada nilai bawaan maupun penimpaan.

Sebutkan nama argumen mana pun untuk mengaturnya secara independen. Misalnya, `Length<step=1pt>` membiarkan panjang tidak terbatas dan memberi kontrol inspektornya kenaikan 1 pt. `Length<12pt, step=1pt>` juga menetapkan batas minimum. Batas dan kenaikan yang dihilangkan menggunakan pengaturan tipe dasar.

### Aturan refleksi

- Kunci bawaan berbentuk `relative/file.ebi::variable_name` (ditambah jalur bidang bersarang seperti `style.fill`). Tetapkan `key="..."` secara eksplisit agar penimpaan yang tersimpan tetap stabil saat nama variabel diubah; kunci duplikat akan gagal.
- `reflect` harus dijalankan satu kali pada cakupan modul, di luar fungsi pembantu, perulangan, dan percabangan. Dalam deklarasi `sig`, `reflect` harus menjadi seluruh penginisialisasi; tempatkan perhitungan pada sinyal terpisah.

### Berbagi nilai antarklip

Di Shrimply, `let gain = reflect(100)` memberi klip sebuah konstanta yang dapat disunting. Gunakan `sig level = reflect(0.25)` saat input juga harus menerima koneksi. Nilai bawaan menyediakan nilai lokal hingga Anda menimpanya atau menghubungkan sumber.

Awali `let` atau `sig` tingkat atas dengan `export` untuk menawarkan nilainya ke klip lain. Misalnya, adegan ini mengekspor angka yang berubah dan warna yang dapat disunting.

```ebi
export let accent = reflect(Color("red"))
mut progress = 0
export sig wave = progress * 0.5
<Box w-100 h-100 fill={accent} opacity={wave}/>
animate(progress, to=1, duration=2s)
```

Di inspektor **Signals** pada klip penerima, pilih ekspor yang kompatibel dari menu **source** milik input. Menu ini menampilkan adegan dan [ekspresi properti](expressions.md) dalam sekuens yang sama serta mengecualikan koneksi yang akan membentuk siklus. Shrimply mengambil sampel sumber pada waktu sekuens saat ini menggunakan jam milik klip sumber sendiri. Pilih **Local** untuk memutuskan koneksi dan mengembalikan nilai lokal Anda. Ekspor yang hilang akan tampil sebagai **Unavailable** hingga Anda memutuskan koneksi atau memilih penggantinya.
