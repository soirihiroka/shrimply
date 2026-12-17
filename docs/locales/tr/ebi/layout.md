# Yerleşim

`Box`, Ebi'nin genel amaçlı yerleşim kapsayıcısı ve yuvarlatılmış dikdörtgenidir. Alt öğeleri flexbox akışıyla düzenler, taşan içeriği kırpar ve kaydırır; ayrıca tipografi, taşma ve boyutlandırma yardımcı sınıflarını [Metin ve Yazı Tipleri](layout/text.md), [Kod](code.md) ve [Matematik (TeX)](layout/tex.md) ile paylaşır.

Kutular üzerindeki yüzey kaplamaları (`Material.*`) ve GPU piksel `Effect` efektleri için [Malzemeler ve Efektler](graphics/materials-and-effects.md) sayfasına bakın. Aynı akış modelini kullanarak eylemleri zaman içinde düzenlemek için [Animasyon](animation.md) sayfasına bakın.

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


## Alt öğeleri düzenleme

Düz bir `Box` şeffaftır, kullanılabilir genişliği doldurur ve alt öğelerini dikey olarak yığar. `flex-row` (veya `flex`) eklemek yatay flex akışına, `flex-col` ise dikey flex akışına geçer. Açık bir genişliği olmayan flex kapsayıcısı içeriğine sığacak şekilde daralır; üst öğeyi kaplaması gerektiğinde `w-full` ekleyin.

| Yardımcı sınıf veya öznitelik | Etki |
| --- | --- |
| `flex-row` (`flex`), `flex-col` | Yatay veya dikey flex yönü (`flex_direction`). |
| `gap-8`, `p-16` | Alt öğeler arasındaki boşluk (`gap`) veya kutu içi dolgu (`padding`). |
| `items-start`, `items-center`, `items-end` | Çapraz eksen hizalaması (`align={Align.Center}`). |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Ana eksen dağılımı (`justify={Justify.SpaceBetween}`). |
| `grow`, `grow-0`, `shrink`, `shrink-0`, `basis-80`, `flex-1`, `flex-none` | Ana eksen büyümesi, daralması ve başlangıç boyutu (`flex_grow`, `flex_shrink`, `flex_basis`). |
| `flex-wrap` | Yer kalmadığında alt öğeleri ek satırlara sarar (`wrap=true`). |

## Boyutlandırma, hizalama ve konumlandırma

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

- `w-240` ve `h-100` boyutları punto cinsinden ayarlar. `w-full` ve `h-full`, üst öğenin içerik kutusunun (veya en üst düzeyde tuvalin) `100%` boyutuna genişler; bir flex satırında daralmayı önlemek için `shrink-0` ekleyin. `w-28%` gibi yüzdelik yardımcı sınıflar da doğrudan etiketlerde çalışır.
- `x_align={Align.Center}` ve `y_align={Align.End}` bir öğeyi yuvası içinde sabitler; `position={[x, y]}` ise onu uzunluk veya yüzde cinsinden kaydırır.
- `absolute` (`position_mode="absolute"`), üst öğenin akışında yer ayırmadan bir öğeyi diğerlerinin üzerine yerleştirir (`relative` varsayılandır).
- Sahnenin arka plan rengini ayarlamak için `bg(Color("dark5"))` çağrısını kullanın (reaktif bir `sig` rengiyle de çalışır); Shrimply'de alt izler üzerinde şeffaf birleştirme için `bg(Color("transparent"))` kullanın.

## Stil yardımcı sınıfları

XML etiketleri, doğrudan tipli öğe parametrelerine dönüştürülen kısa yardımcı öznitelikleri kabul eder. Açık `name={value}` öznitelikleri her zaman yardımcı varsayılanlarını geçersiz kılar.

| Kategori | Yardımcı sınıflar | Karşılığı |
| --- | --- | --- |
| Yüzey ön ayarları | `card`, `raised`, `pill`, `suggested`, `destructive` | Önceden yapılandırılmış `radius`, `fill` ve `padding` (`card` = `card_bg_dark` üzerinde 12pt yarıçap/dolgu; `pill` = tam yarıçap + 8pt dolgu). |
| Köşe yarıçapı | `rounded-none`, `rounded-sm` (4pt), `rounded` (8pt), `rounded-lg` (12pt), `rounded-xl` (18pt), `rounded-full`, `rounded-N` | Punto cinsinden `radius` (veya `"full"`). Squircle köşeler için `Box` üzerinde `corner_style="continuous"` ile birleştirin. |
| Dolgu ve gradyanlar | `bg-COLOR`, `bg-linear-to-{t,tr,r,br,b,bl,l,tl}` + `from-*` / `via-*` / `to-*` | Düz `fill` veya `LinearGradient`; bkz. [Renkler ve Gradyanlar](graphics.md#linear-gradients). |
| Kenarlıklar | `border` (1pt), `border-N`, `border-COLOR` | Punto cinsinden `border_width` ve `border_color`. |
| Boyut ve boşluklar | `w-N`, `w-N%`, `w-full`, `h-N`, `h-N%`, `h-full`, `basis-N`, `p-N`, `gap-N` | `width`, `height`, `flex_basis`, `padding` ve `gap`. |
| Tipografi | `text-sm` (12pt), `text-base` (16pt), `text-lg` (20pt), `text-xl` (24pt), `title` (32pt), `text-COLOR` | `font_size` ve metin `fill` rengi; bkz. [Metin ve Yazı Tipleri](layout/text.md). |
| Satır sarma ve taşma | `whitespace-*`, `wrap-*`, `overflow-*`, `overflow-x-*`, `overflow-y-*` | Metin sarma ve kaydırma kırpma kuralları. |

## Taşma ve kaydırma

Alt öğeleri kırpmak ve kaydırma konumlarını canlandırmak için bir `Box` üzerinde `overflow` (veya `overflow_x` ile `overflow_y`) ayarlayın:

- `"auto"`: içerik taştığında kaydırma çubuğu gösterir
- `"scroll"`: her zaman kaydırma çubuğu gösterir
- `"hidden"`: içeriği kırpar ve kaydırma çubuğu olmadan programatik olarak kaydırır
- `"visible"`: alt öğelerin kutu dışına taşmasına izin verir (her iki eksen de `"visible"` olmalıdır)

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

Her iki eksen için `to`, tek eksen için `x` veya `y`, ya da bir [Kod](code.md) bloğunda `line` / `range` (1 tabanlı satır numaraları) geçirin. Birden çok görünümde `scroll={offset}` bağlaması yapıp `offset` değerini `animate(...)` ile canlandırarak bunları eşzamanlı kaydırabilirsiniz.

## Eklentiler ve yerleşim sorguları

Bir belirtme çizgisini, rozeti veya etiketi başka bir öğe hareket ederken, boyutlanırken veya dönerken ona sabit tutmak için `Attach` kullanın:

```ebi-signature
Attach(
    target: Element,
    child: Element,
    at: List<Percent, 2> = [50%, 50%],
    origin: List<Percent, 2> = [50%, 50%],
    offset: List<Length, 2> = [0pt, 0pt]
): Element
```

`Attach(card, badge, at=[50%, 0%], origin=[50%, 100%], offset=[0pt, -6pt])`, `badge` öğesinin alt ortasını, yerleşim ve döndürme sonrasındaki eksene hizalı sınırlarını kullanarak (taşan alt öğeler hariç) `card` öğesinin üst ortasından 6 punto yukarıya yerleştirir ve her iki öğeyi de sahneye bağlar. Göreli hareket için `child.position` değerini sıfırda bırakın ve `offset` değerini canlandırın. `Attach` ile kayan bir 2B kamerayı birleştiren canlı bir demo için [2B ve 3B Sahneler](elements/scenes.md#2d-scenes-and-cameras) sayfasına bakın.

Sahneye bağlamadan önce statik başlangıç yerleşim geometrisini incelemek için (animasyon izleri hariç):

| İşlev | Döndürdüğü değer |
| --- | --- |
| `element_bounds(item, within=group)` | Tuval merkezine göre `{min, max}` noktaları. |
| `element_anchor(item, at=[50%, 50%], within=group)` | `item` sınırları üzerinde yüzdelik çapa noktası. |
| `local_to_world(item, point, within=group)` | `item` yerel koordinatlarını (`Box` üzerinde sol üst başlangıçlı) tuval koordinatlarına eşler. |
| `world_to_local(item, point, within=group)` | Tuval koordinatlarından `item` yerel koordinatlarına ters eşleme. |

`within` belirtilmezse `item` tek başına yerleştirilir.
