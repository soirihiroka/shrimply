# Animasi

Ebi menata animasi dalam waktu sebagaimana [Box](layout.md) menata elemen dalam ruang. `Animation` menjadwalkan elemen turunannya. Atribut `gap`, `padding`, dan `margin` miliknya menerima durasi seperti `250ms`, sedangkan bentuk-bentuknya tetap menggunakan poin atau persentase untuk posisinya.

```ebi-demo-open
fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} font_weight={650} fill="light1" position={[x, 37%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let rise = [0%, -44%]
let fall = [0%, 44%]

fn bob(item: Element, leg: Duration): Animation {
    return <Animation flow="sequence">
        {item.shift(rise, duration=leg, ease="smootherstep")}
        {item.shift(fall, duration=leg, ease="smootherstep")}
    </Animation>
}

fn square(x: Percent, color: Color): Element {
    return <Box w-32 h-32 rounded-6 fill={color} position={[x, 16%]}
        x_align={Align.Center} y_align={Align.Center} />
}

let blue = square(-33%, Color("blue3"))
let violet = square(-11%, Color("purple3"))
let orange = square(11%, Color("orange2"))
let green = square(33%, Color("green3"))

<Animation>
    {caption(-33%, "Parallel")}
    {caption(-11%, "Sequence")}
    {caption(11%, "Offset")}
    {caption(33%, "Repeat")}
    {blue}{violet}{orange}{green}
</Animation>

<Animation duration={3s}>
    <Animation flow="parallel">
        {bob(blue, 950ms)}
        {blue.rotate_to(180deg, duration=1.9s, ease="linear")}
    </Animation>
    <Animation flow="sequence" padding={150ms} gap={180ms}>
        {violet.shift(rise, duration=650ms, ease="smootherstep")}
        <Animation margin_start={150ms}>
            {violet.rotate_to(180deg, duration=650ms, ease="linear")}
        </Animation>
        {violet.shift(fall, duration=650ms, ease="smootherstep")}
    </Animation>
    <Animation position_mode="absolute" offset={750ms}>
        {bob(orange, 650ms)}
    </Animation>
    {bob(green, 350ms).repeat(4)}
</Animation>
```


## Alur dan spasi

| Kontrol | Efek pada linimasa |
| --- | --- |
| `flow="parallel"` | Elemen turunan berjalan bersamaan secara default. Masing-masing memiliki durasinya sendiri. Grup berukuran otomatis mengambil rentang dalam alur terpanjang ditambah padding-nya sendiri. |
| `flow="sequence"` | Elemen turunan diputar secara berurutan. Pernyataan animasi tingkat atas juga diputar secara berurutan. |
| `gap` | Menyisipkan waktu di antara elemen turunan yang berdekatan dalam suatu urutan. |
| `stagger={150ms}` | Dalam alur paralel, menambahkan 150ms ke penundaan mulai setiap anak berikutnya. Anak absolut mempertahankan waktunya sendiri dan tidak dihitung dalam penundaan. |
| `padding`, `padding_start`, `padding_end` | Mencadangkan waktu di awal dan akhir grup. `padding` mengatur kedua sisi, dan atribut khusus sisi dapat menimpanya. |
| `margin`, `margin_start`, `margin_end` | Mencadangkan waktu di sekitar elemen turunan dalam alur induknya. `margin` mengatur kedua sisi. |
| `wait(500ms)` | Menambahkan jeda eksplisit sebagai elemen turunan atau pernyataan tingkat atas. |
| `wait_until("reveal", at=2s)` | Menahan adegan saat ini hingga dua detik dari awal sumber Ebi. |


### Sinkronkan dengan narasi

Gunakan `wait_until` langsung di skrip utama, sekali per nama literal yang unik. Sebuah penanda (cue) harus berada pada atau setelah animasi sebelumnya berakhir. Aksi berikutnya dimulai pada penanda tersebut, sehingga menyunting jeda sebelumnya tetap mempertahankan penanda berikutnya pada waktu yang ditentukan.

```ebi-scene
scenes/cues.ebi
```

Di Shrimply, seret sebuah nama di sepanjang bagian bawah klip Ebi untuk mengubah waktunya pada klip tersebut. Penanda akan menempel ke bingkai proyek dan tetap berada di dalam jeda yang tersedia. Lepaskan untuk menyimpan satu suntingan, atau urungkan untuk mengembalikan waktu lamanya. Pegangan pemangkasan klip diprioritaskan di bagian tepi. Label muncul pada lintasan asli di tingkat atas. Anda juga dapat menyunting waktunya di inspektor, termasuk saat label terlalu berdekatan untuk ditampilkan. CLI menerima penimpaan durasi seperti `--set cue.reveal='"3/2s"'`.

## Meratakan kerja dalam durasi tetap

Atur `duration` suatu grup untuk memberinya jendela waktu. Gunakan `justify` untuk mendistribusikan waktu luang di dalam jendela tersebut, setelah padding, jeda, dan margin. Setiap persegi di bawah ini memiliki gerakan naik, kembali, dan jendela tiga detik yang sama.

```ebi-demo-open
type Alignment = "start" | "center" | "end" | "between" | "around" | "evenly"

fn compare(x: Percent, mode: Alignment): Animation {
    let tile = <Box w-22 h-22 rounded-5 bg-blue3 position={[x, 20%]}
        x_align={Align.Center} y_align={Align.Center} />
    return <Animation>
        <Text font_size={10pt} fill="light1" position={[x, 39%]}
            x_align={Align.Center} y_align={Align.Center}>{mode}</Text>
        {tile}
        <Animation flow="sequence" duration={3s} justify={mode}>
            {tile.shift([0%, -50%], duration=550ms, ease="smootherstep")}
            {tile.shift([0%, 50%], duration=550ms, ease="smootherstep")}
        </Animation>
    </Animation>
}

<Animation>
    {compare(-40%, "start")}
    {compare(-24%, "center")}
    {compare(-8%, "end")}
    {compare(8%, "between")}
    {compare(24%, "around")}
    {compare(40%, "evenly")}
</Animation>
```

- `start`, `center`, dan `end` menempatkan urutan sebagai satu blok. Dalam alur paralel, `center` dan `end` meratakan setiap elemen turunan terhadap jendela secara individual.
- `between` menempatkan seluruh waktu luang di antara gerakan, sehingga persegi tersebut berada di puncak paling lama.
- `around` memberi tepi luar setengah waktu luang dibandingkan ruang di antara gerakan. `evenly` memberi setiap ruang porsi yang sama.

## Mengatur ukuran, offset, dan memotong grup

| Kontrol | Efek pada linimasa |
| --- | --- |
| `duration="auto"` | Default. Mengukur elemen turunan dalam alur milik grup. |
| `duration="match_parent"` | Menggunakan durasi konten induk yang dibatasi setelah padding dan margin elemen turunan. Berikan induk durasi tetap atau durasi yang diselesaikan dari induknya sendiri. |
| `offset` | Menggeser elemen turunan lebih awal atau lebih lambat dari jadwal mulainya. Elemen turunan relatif tetap mempertahankan slot aslinya dalam urutan. |
| `position_mode="absolute"` | Menempatkan elemen turunan dari awal konten induk, ditambah offset dan margin awalnya. Elemen ini memakan nol waktu dalam alur induk. |
| `overflow="hidden"` | Default. Memotong aksi elemen turunan ke jendela grup. Gerakan yang terpotong menahan nilai yang dicapainya pada batas tersebut. |
| `overflow="visible"` | Membiarkan elemen turunan terus berjalan melampaui jendela grup, dalam batas waktu penutup mana pun. |


```ebi-demo-open
fn marker(x: Percent, color: Color): Element {
    return <Box w-30 h-30 rounded-6 fill={color} position={[x, 18%]}
        x_align={Align.Center} y_align={Align.Center} />
}

fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} fill="light1" position={[x, 39%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let blue = marker(-33%, Color("blue3"))
let purple = marker(-11%, Color("purple3"))
let orange = marker(11%, Color("orange2"))
let green = marker(33%, Color("green3"))
let rise = [0%, -46%]
let fall = [0%, 46%]

fn round_trip(item: Element, clipping: "hidden" | "visible"): Animation {
    return <Animation flow="sequence" duration={1.5s} overflow={clipping}>
        {item.shift(rise, duration=1s, ease="linear")}
        {item.shift(fall, duration=1s, ease="linear")}
    </Animation>
}

<Animation>
    {caption(-33%, "Fill time")}
    {caption(-11%, "Start early")}
    {caption(11%, "Clip")}
    {caption(33%, "Overflow")}
    {blue}{purple}{orange}{green}
</Animation>

<Animation duration={3s} padding={250ms}>
    <Animation duration="match_parent" target={blue}>
        <MoveTo to={Curve(points=[[-33%, 18%], [-33%, -28%], [-33%, 18%]])}
            duration="match_parent" ease="linear" />
    </Animation>
    <Animation flow="sequence" padding_start={250ms} gap={150ms}>
        <Animation offset={-250ms}>
            {purple.shift(rise, duration=750ms, ease="linear")}
        </Animation>
        {purple.shift(fall, duration=750ms, ease="linear")}
    </Animation>
    {round_trip(orange, "hidden")}
    {round_trip(green, "visible")}
</Animation>
```

## Menggunakan ulang dan mengulang rencana

Tetapkan `Animation` ke suatu variabel atau kembalikan dari sebuah fungsi, lalu tempatkan di lokasi yang Anda inginkan untuk diputar. Fungsi `bob` pada demo mengembalikan suatu urutan. `bob(green, 350ms).repeat(4)` memutarnya empat kali bersamaan dengan objek lainnya. Gunakan `.repeat(forever)` untuk siklus positif terbatas yang terus berjalan. Jendela penutup tetap dapat memotong perulangan tak terbatas. Gunakan `wait(forever)` untuk menahan bingkai saat ini tanpa batas waktu.

## Metode animasi

Panggil metode-metode ini pada sebuah elemen atau daftar elemen. Sebuah aksi menampilkan targetnya saat dimulai. Tampilkan visual lebih awal dengan menempatkan nama atau XML-nya langsung di dalam skrip atau sebagai turunan dari `Animation`. Atur `duration` dan `ease` sesuai kebutuhan. Durasi default adalah `300ms`. Gerakan menggunakan `"spring"` secara default, sedangkan pemudaran, pengisian warna, dan penyingkapan menggunakan `"smootherstep"` secara default.

| Metode | Efek |
| --- | --- |
| `move_to([x, y])`, `shift([dx, dy])` | Mengatur posisi atau menambahkan offset. Gunakan satuan panjang atau persentase. |
| `rotate_to(angle)`, `scale_to(number)` | Memutar atau menskalakan. `Box` berputar mengelilingi titik tengah persegi panjang tata letaknya yang telah diselesaikan. |
| `transform_to(to)` | Mengubah bentuk suatu elemen menjadi bentuk target sambil mempertahankan identitas penerimanya. |
| `transform_from_copy(from)` | Menganimasikan penerima dari salinan sumber, sambil membiarkan sumber tetap di tempatnya. |
| `fill_to(color)` | Mengubah warna isi. |
| `fade_in()`, `fade_out()` | Menganimasikan opasitas. |
| `create()`, `uncreate()` | Menggambar atau menghapus garis luar vektor. |
| `write()`, `unwrite()` | Menelusuri dan mengisi atau menghapus garis luar. |
| `grow_from_center()`, `shrink_to_center()` | Menskalakan elemen berukuran tetap, terpusat, dan tidak berputar. |
| `expand_x(origin=50%)`, `stretch_x_to(number, origin=50%)` | Menyingkap atau menskalakan secara horizontal dari suatu titik asal. |
| `ripple(origin=[0.5, 0.5], tint=..., grain=1)` | Memutar gelombang tekan sesaat melintasi `Box` (`[0, 0]` kiri-atas hingga `[1, 1]` kanan-bawah; durasi bawaan `825ms`). |

Gunakan `animate(input, to=value, duration=1s)` untuk mengubah [variabel yang dapat diubah](variables.md). Teruskan `curve=` untuk menganimasikan melalui [bingkai kunci](types/curves.md).

### Tag animasi XML

Setiap metode animasi elemen juga memiliki tag berhuruf kapital yang sesuai (seperti `<MoveTo>`, `<Shift>`, `<RotateTo>`, `<ScaleTo>`, `<FadeIn>`, `<FadeOut>`, `<FillTo>`, `<Create>`, `<Write>`, `<TransformTo>`, dan `<Ripple>`) yang mewarisi `target={element}` dari grup `<Animation target={...}>` pembungkusnya (seperti pada contoh `duration="match_parent"` di atas).

### Mengubah bentuk

```ebi-scene
scenes/transform.ebi
```


Teruskan daftar berukuran sama untuk mengubah beberapa bentuk secara bersamaan. Pemasangan mengikuti urutan daftar. Dengan `match_shapes=true`, geometri lokal yang identik dipasangkan terlebih dahulu tanpa memperhatikan posisi, rotasi, skala, dan warna. Bentuk yang tersisa dipasangkan secara berurutan.

Gunakan elemen `Path` statis atau elemen `Box` kosong dengan panjang tetap dan isi warna solid. Pasangkan garis terbuka dengan garis terbuka, garis tertutup dengan garis tertutup, dan bentuk terisi dengan bentuk terisi. Gunakan koordinat induk, perataan, gaya garis, batas, efek, peregangan, dan penyingkapan yang sama untuk setiap pasangan. Untuk jalur terpusat, atur kedua perataan Box ke `Align.Center`. Simpan padding, clipping, dan material pada Box penampung. Transformasi mengendalikan bentuk, posisi, rotasi, skala, warna isi, dan opasitas secara bersamaan.

## Pemeriksaan visual

Gunakan `assert(inside_canvas(card), at=1s)` untuk menangkap elemen yang berada di luar layar. Relasi lainnya meliputi `above`, `below`, `left_of`, `right_of`, `contains`, `overlaps`, `disjoint`, dan `touches`. Sebagai contoh, `always(one.above(two))` menguji keseluruhan animasi.
