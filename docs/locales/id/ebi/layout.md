# Tata Letak

`Box` adalah wadah tata letak serbaguna sekaligus persegi panjang bersudut membulat di Ebi. Elemen ini menyusun elemen anak dengan alur flexbox, memotong dan menggulir konten yang meluap, serta berbagi utilitas tipografi, luapan, dan pengaturan ukuran dengan [Teks dan Fon](layout/text.md), [Kode](code.md), dan [Matematika (TeX)](layout/tex.md).

Untuk lapisan permukaan (`Material.*`) dan efek piksel GPU (`Effect`) pada kotak, lihat [Material dan Efek](graphics/materials-and-effects.md). Untuk menyusun aksi sepanjang waktu menggunakan model alur yang sama, lihat [Animasi](animation.md).

```ebi-demo-open
fn tiles(): List<Element> {
    return [
        <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-purple3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-orange3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-green3/>,
    ]
}

let row_count = 4
let label_height = 15pt
let section_gap = 5pt

fn caption(label: String): Element {
    return <Text text-sm height={label_height} fill="light1">{label}</Text>
}

mut compression = 0
sig row_width = 100% - 42% * compression
sig row_height = 32pt - 6pt * compression
sig column_width = 100% - 18% * compression
sig column_height = row_count * row_height + (row_count - 1) * (label_height + 2 * section_gap)

<Box w-94% h-244 p-10 gap-12 flex-row items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Box w-70% shrink-0 flex-col gap={section_gap}>
        {caption("Fixed gap")}
        <Box width={row_width} height={row_height} p-6 flex-row gap-10 items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space between")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-between items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space around")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-around items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Row growth")}
        <Box width={row_width} height={row_height} p-6 gap-10 flex-row rounded-8 bg-dark3>
            <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>
            <Box basis-48 grow h-full rounded-5 bg-purple3/>
            <Box basis-52 flex_grow={2} h-full rounded-5 bg-orange3/>
            <Box w-26 h-full shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
    <Box grow flex-col gap={section_gap}>
        {caption("Column growth")}
        <Box width={column_width} height={column_height} p-6 gap-6 flex-col items-center rounded-8 bg-dark3>
            <Box w-26 h-18 shrink-0 rounded-5 bg-blue3/>
            <Box w-26 basis-60 grow rounded-5 bg-purple3/>
            <Box w-26 basis-60 flex_grow={2} rounded-5 bg-orange3/>
            <Box w-26 h-18 shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
</Box>

wait(450ms)
animate(compression, to=1, duration=1100ms, ease="smootherstep")
wait(450ms)
animate(compression, to=0, duration=1100ms, ease="smootherstep")
```


## Mengatur posisi anak

Sebuah `Box` biasa bersifat transparan, mengisi lebar yang tersedia, dan menumpuk elemen anaknya secara vertikal. Menambahkan `flex-row` (atau `flex`) beralih ke alur flex horizontal, sedangkan `flex-col` beralih ke alur flex vertikal. Wadah flex tanpa lebar eksplisit akan menyusut mengikuti isinya; tambahkan `w-full` jika wadah harus membentang selebar induknya.

| Utilitas atau atribut | Efek |
| --- | --- |
| `flex-row` (`flex`), `flex-col` | Arah flex horizontal atau vertikal (`flex_direction`). |
| `gap-8`, `p-16` | Jarak antar anak (`gap`) atau ruang di dalam kotak (`padding`). |
| `items-start`, `items-center`, `items-end` | Perataan sumbu silang (`align={Align.Center}`). |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Distribusi sumbu utama (`justify={Justify.SpaceBetween}`). |
| `grow`, `grow-0`, `shrink`, `shrink-0`, `basis-80`, `flex-1`, `flex-none` | Pertumbuhan, penyusutan, dan ukuran awal pada sumbu utama (`flex_grow`, `flex_shrink`, `flex_basis`). |
| `flex-wrap` | Membungkus anak ke baris tambahan saat ruang habis (`wrap=true`). |

## Ukuran, perataan, dan posisi

```ebi-demo-open
fn tile(width: Length, color: Color): Element {
    return <Box width={width} h-26 shrink-0 rounded-5 fill={color}/>
}

mut wrap_width = 100%

<Box w-94% p-12 gap-7 flex-col items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Text text-sm fill="light1">Fixed, growing, and percentage widths</Text>
    <Box w-full h-42 p-6 gap-6 flex-row rounded-8 bg-dark3>
        <Box w-66 h-full shrink-0 rounded-5 bg-blue4 flex-row items-center justify-center>
            <Text text-sm fill="light1">66pt</Text>
        </Box>
        <Box basis-48 grow h-full rounded-5 bg-purple4 flex-row items-center justify-center>
            <Text text-sm fill="light1">Grow</Text>
        </Box>
        <Box w-28% h-full rounded-5 bg-green5 flex-row items-center justify-center>
            <Text text-sm fill="light1">28%</Text>
        </Box>
    </Box>
    <Text text-sm fill="light1">Wrapping fixed-width tiles</Text>
    <Box width={wrap_width} p-6 gap-6 flex-row flex-wrap rounded-8 bg-dark3>
        {tile(50pt, Color("blue3"))}
        {tile(66pt, Color("purple3"))}
        {tile(42pt, Color("orange3"))}
        {tile(58pt, Color("green3"))}
        {tile(46pt, Color("red3"))}
        {tile(62pt, Color("yellow3"))}
    </Box>
</Box>

wait(600ms)
animate(wrap_width, to=55%, duration=900ms, ease="smootherstep")
wait(600ms)
animate(wrap_width, to=100%, duration=900ms, ease="smootherstep")
```

- `w-240` dan `h-100` mengatur ukuran dalam poin. `w-full` dan `h-full` meluas hingga `100%` kotak konten induk (atau kanvas di tingkat atas); tambahkan `shrink-0` dalam baris flex agar tidak menyusut. Utilitas persentase seperti `w-28%` juga dapat digunakan langsung pada tag.
- `x_align={Align.Center}` dan `y_align={Align.End}` menambatkan elemen di dalam slotnya, sedangkan `position={[x, y]}` menggesernya berdasarkan panjang atau persentase.
- `absolute` (`position_mode="absolute"`) menempatkan elemen di atas elemen lain tanpa menyisakan ruang di alur induk (`relative` adalah bawaan).
- Panggil `bg(Color("dark5"))` (termasuk dengan warna reaktif `sig`) untuk mengatur warna latar belakang adegan; gunakan `bg(Color("transparent"))` untuk pengomposisian transparan di atas trek bawah di Shrimply.

## Utilitas gaya

Tag XML menerima atribut utilitas ringkas yang langsung diterjemahkan ke parameter elemen bertipe. Atribut eksplisit `name={value}` selalu menimpa nilai bawaan utilitas.

| Kategori | Utilitas | Dijabarkan menjadi |
| --- | --- | --- |
| Prasetel permukaan | `card`, `raised`, `pill`, `suggested`, `destructive` | `radius`, `fill`, dan `padding` prakonfigurasi (`card` = radius/padding 12pt pada `card_bg_dark`; `pill` = radius penuh + padding 8pt). |
| Radius sudut | `rounded-none`, `rounded-sm` (4pt), `rounded` (8pt), `rounded-lg` (12pt), `rounded-xl` (18pt), `rounded-full`, `rounded-N` | `radius` dalam poin (atau `"full"`). Gabungkan dengan `corner_style="continuous"` pada `Box` untuk sudut squircle. |
| Isian dan gradien | `bg-COLOR`, `bg-linear-to-{t,tr,r,br,b,bl,l,tl}` + `from-*` / `via-*` / `to-*` | `fill` solid atau `LinearGradient`; lihat [Warna dan Gradien](graphics.md#linear-gradients). |
| Batas | `border` (1pt), `border-N`, `border-COLOR` | `border_width` dalam poin dan `border_color`. |
| Ukuran dan jarak | `w-N`, `w-N%`, `w-full`, `h-N`, `h-N%`, `h-full`, `basis-N`, `p-N`, `gap-N` | `width`, `height`, `flex_basis`, `padding`, dan `gap`. |
| Tipografi | `text-sm` (12pt), `text-base` (16pt), `text-lg` (20pt), `text-xl` (24pt), `title` (32pt), `text-COLOR` | `font_size` dan `fill` teks; lihat [Teks dan Fon](layout/text.md). |
| Pemenggalan dan luapan | `whitespace-*`, `wrap-*`, `overflow-*`, `overflow-x-*`, `overflow-y-*` | Aturan pemenggalan teks dan pemotongan guliran. |

## Luapan dan pengguliran

Atur `overflow` (atau `overflow_x` dan `overflow_y`) pada `Box` untuk memotong anak dan menganimasikan offset guliran:

- `"auto"`: menampilkan bilah gulir saat konten meluap
- `"scroll"`: selalu menampilkan bilah gulir
- `"hidden"`: memotong konten dan menggulir secara terprogram tanpa bilah gulir
- `"visible"`: memungkinkan anak melampaui batas kotak (kedua sumbu harus `"visible"`)

```ebi-demo-open
fn Row(label: String, color: String): Element {
    return <Box shrink-0 p-12 rounded-lg fill={Color(color)}>
        <Text text-lg>{label}</Text>
    </Box>
}

let viewport = <Box w-54% h-52% flex-col p-10 gap-8 rounded-xl bg-card_bg_dark
    overflow-y-auto x_align={Align.Center} y_align={Align.Center}>
    {Row("01 · Start", "blue4")}
    {Row("02 · Keep going", "purple4")}
    {Row("03 · Almost there", "green5")}
    {Row("04 · End", "orange5")}
</Box>
viewport
wait(400ms)
viewport.scroll_to(y=100%, duration=1.3s, ease="smootherstep")
wait(400ms)
viewport.scroll_to(y=0%, duration=1.3s, ease="smootherstep")
```

```ebi-signature
view.scroll_to(
    to?: List<Length, 2> | List<Percent, 2>,
    x?: Length | Percent, y?: Length | Percent,
    line?: Number, range?: CodeRange,
    align: "nearest" | "start" | "center" | "end" = "nearest",
    duration: Duration = 300ms, ease: Easing = "spring"
): Animation
```

Teruskan `to` untuk kedua sumbu, `x` atau `y` untuk satu sumbu, atau `line` / `range` pada blok [Kode](code.md) (nomor baris berbasis 1). Ikat `scroll={offset}` pada beberapa tampilan dan animasikan `offset` dengan `animate(...)` agar semuanya bergulir serempak.

## Penambatan dan kueri tata letak

Gunakan `Attach` agar keterangan, lencana, atau label tetap tertambat pada elemen lain saat elemen tersebut bergerak, berubah ukuran, atau berputar:

```ebi-signature
Attach(
    target: Element,
    child: Element,
    at: List<Percent, 2> = [50%, 50%],
    origin: List<Percent, 2> = [50%, 50%],
    offset: List<Length, 2> = [0pt, 0pt]
): Element
```

`Attach(card, badge, at=[50%, 0%], origin=[50%, 100%], offset=[0pt, -6pt])` menempatkan bagian tengah bawah `badge` 6 poin di atas bagian tengah atas `card` menggunakan batas sejajar sumbu setelah tata letak dan rotasi (tidak termasuk anak yang meluap), lalu memasang kedua elemen tersebut. Biarkan `child.position` pada nol dan animasikan `offset` untuk gerakan relatif. Untuk demo langsung yang menggabungkan `Attach` dengan kamera 2D yang bergeser, lihat [Adegan 2D dan 3D](elements/scenes.md#2d-scenes-and-cameras).

Untuk memeriksa geometri tata letak statis awal sebelum pemasangan (tidak termasuk trek animasi):

| Fungsi | Mengembalikan |
| --- | --- |
| `element_bounds(item, within=group)` | Titik `{min, max}` relatif terhadap pusat kanvas. |
| `element_anchor(item, at=[50%, 50%], within=group)` | Titik pada jangkar persentase di batas `item`. |
| `local_to_world(item, point, within=group)` | Memetakan koordinat lokal `item` (asal kiri atas pada `Box`) ke koordinat kanvas. |
| `world_to_local(item, point, within=group)` | Pemetaan balik dari koordinat kanvas ke koordinat lokal `item`. |

Menghilangkan `within` menata `item` secara terpisah.
