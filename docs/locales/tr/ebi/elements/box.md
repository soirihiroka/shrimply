# Box ve Yerleşim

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

Kutular yeniden boyutlandırıldıkça `gap-10`, ilk satırdaki karoları birbirinden 10 punto uzaklıkta tutar.
`justify-between` kullanılabilir alanı karoların arasına yerleştirir. `justify-around`
ile dış boşluklar, karolar arasındaki boşlukların yarısı genişliğinde olur.

Büyüme örneklerinde mavi ve yeşil karolar, `shrink-0` ile ana eksen boyutlarını
korur. Mor ve turuncu karolar `basis-*` boyutlarından başlar ve yer kalmadığında
küçülür. Büyümek için yer olduğunda turuncu, morun iki katı kadar ek alan alır.
Bu, satırdaki genişlikleri ve sütundaki yükseklikleri değiştirir.

Eylemlerin ne zaman oynatılacağını planlamak için [Animasyon](../animation.md) kullanın. Boşluk ve dolgu değerleri süreleri kullanır.

## Alt öğeleri düzenleme

Bir `Box` varsayılan olarak saydamdır ve alt öğelerini dikey olarak sıralar. Sade bir `Box` kullanılabilir genişliği doldurur ve yüksekliğini alt öğelerinden alır. Yatay akış için `flex-row`, dikey esnek akış için `flex-col` kullanın. Genişliği belirtilmemiş bir esnek kutu, içeriğini kullanılabilir genişliğe sığdırır. Bu alanı doldurmak için `w-full` ekleyin.

| Yararlı öznitelikler | Etki |
| --- | --- |
| `gap-8`, `p-16` | Alt öğeler arasına veya içeriğin etrafına boşluk ekler. |
| `items-start`, `items-center`, `items-end` | Alt öğeleri akışa dik eksende hizalar. |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Alt öğeleri akış boyunca dağıtır. |
| `grow`, `shrink`, `basis-80` | Bir alt öğenin kullanılabilir alanı nasıl kullanacağını denetler. |
| `flex-wrap` | Alt öğeler için yer kalmadığında yeni bir satır veya sütun başlatır. |

## Öğeleri boyutlandırma ve yerleştirme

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

İlk karo 66 puntoluk genişliğini korur. İkincisi 48 puntoluk bir taban boyuttan başlar ve boş alana doğru büyür. Üçüncüsü satırın içerik genişliğinin %28'inden başlar. İkinci satırda `flex-wrap`, kapsayıcı daraldıkça karoları yeni satırlara taşır.

Boyutu punto cinsinden ayarlamak için `w-240` veya `h-100` kullanın. Tailwind'de olduğu gibi `w-full`, `width={100%}` ifadesinin kısaltmasıdır. Üst öğenin dolgudan sonraki içerik genişliğini ya da en üst düzey bir öğe için tuval genişliğini kullanır. Bir esnek satırda kardeş öğelerle alanı paylaşmak için küçülebilir. Öğenin tam genişliğini koruması gerektiğinde `shrink-0` kullanın.

Diğer yüzdeler için `width={60%}` veya üst öğenin ayarlanmış yüksekliğini doldurmak için `h-full` kullanın. Açık öznitelikler yardımcı sınıfları geçersiz kılar.

Öğenin kendisini hizalamak için `x_align={Align.Center}` veya `y_align={Align.End}` kullanın. `position={[x, y]}` öğeyi kaydırır. `absolute` özelliğine sahip bir alt öğe, akışta yer kaplamadan kardeş öğelerin üzerine binebilir. Kırpılmış, kaydırılabilir bir kutu için [Kaydırma](#scrolling) bölümüne bakın.

## Yüzey malzemeleri

Bir `Box`, olağan yerleşim özniteliklerinin yanı sıra bir `material` kabul eder.
`corner_style="continuous"`, her düz kenardan köşeye geçişi yumuşatır.

```ebi-demo-open
fn<sig> sheen(ctx: ShaderContext, sig sweep: Number, shade: Color, shine: Color): Color {
    let light = max(0, 1 - 4 * abs(ctx.u - 0.45 * ctx.v - sweep))
    return Rgb(
        lerp(shade.to_rgb().red, shine.to_rgb().red, light),
        lerp(shade.to_rgb().green, shine.to_rgb().green, light),
        lerp(shade.to_rgb().blue, shine.to_rgb().blue, light),
    )
}

mut progress = 0.12
sig sweep = -0.42 + 1.46 * progress
let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("yellow1").alpha(24%))
let press_example = <Box w-full h-108 rounded-18 corner_style="continuous" fill="purple5"/>
let highlight = sheen(sweep = sweep, shade = Color("dark4"), shine = Color("blue1"))

<Box w-full h-full p-14 gap-10 flex-row items-center fill="dark4">
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Glass</Text>
        <Box w-full h-108 rounded-14 flex-row items-center justify-center fill="dark3" overflow="hidden">
            <Box absolute w-full h-full p-6 gap-5 flex-row>
                <Box flex-1 h-full rounded-3 fill="orange1"/>
                <Box flex-1 h-full rounded-3 fill="blue2"/>
                <Box flex-1 h-full rounded-3 fill="green1"/>
                <Box flex-1 h-full rounded-3 fill="purple2"/>
                <Box flex-1 h-full rounded-3 fill="yellow1"/>
            </Box>
            <Box w-76% h-66% rounded-18 corner_style="continuous" material={glass}/>
        </Box>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Press ripple</Text>
        {press_example}
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader = highlight)}/>
    </Box>
</Box>

<Animation flow="parallel">
    {press_example.ripple(tint = Color("purple1").alpha(85%), origin = [0.27, 0.58], grain = 0.65)}
    {animate(progress, to = 1, duration = 1.8s, ease = "linear")}
</Animation>
wait(350ms)
```

- `Material.glass` aynı katmandaki önceki çizimleri örnekler. Arka planı kırar
  ve bulanıklaştırır. Aydınlık kenar ve daha koyu eğim, renklendirilmiş arka
  planın parlaklığına yanıt verir. `blur` değerini punto cinsinden Gauss standart
  sapmasına, `refraction` değerini ise punto cinsinden azami bükülmeye
  ayarlayın. Gücünü ayarlamak için renk tonunun alfa değerini değiştirin.
- `Material.shader` doğrudan kutu yüzeyinde bir GPU işlevi çalıştırır.
  Bağlı bir `sig` argümanı, sinyal değiştikçe gölgelendiriciyi günceller.
  `ShaderContext` alanları için [GPU işlevleri](../functions.md#gpu-functions) bölümüne bakın.

### Kağıt

`Material.paper` pürüzsüz bir sayfa üzerinde ince lifler ve hafif gradyan
gürültüsü gösterir. Sayfanın temel tonu için `color`, doku yoğunluğu için
0 ile 1 arasında `grain` ve dokuyu boyutlandırmak için 0,01 ile 100 arasında
`scale` ayarlayın. Yüzey kaplaması kutusuyla birlikte hareket eder ve döner.

Yinelenebilir bir desen için `seed` değerini bir tam sayıya ayarlayın. Kesirli
tohum değerleri komşu desenleri harmanlar. Aşağıdaki mavi kağıt, `seed`
değerini 0'dan 2'ye ve tekrar geriye doğru canlandırır.

```ebi-demo-open
let white = Material.paper()
let blue = Color("blue1")
mut seed = 0
sig blue_paper = Material.paper(color = blue, seed = seed)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Paper</Text>
        <Box w-full h-144 rounded-4 material={white}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Blue paper</Text>
        <Box w-full h-144 rounded-4 material={blue_paper}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-144 rounded-4 material={Material.eggshell(color = blue)}/>
    </Box>
</Box>

animate(seed, to = 2, duration = 3s, ease = "linear")
animate(seed, to = 0, duration = 3s, ease = "linear")
```

### Yumurta kabuğu

`Material.eggshell` yüzeye, taneciklerin altında yumuşak ton geçişleri bulunan
ince, pütürlü bir doku kazandırır. Sağdaki örnek, yanındaki kağıtla aynı mavi
tonu kullanır. Yumurta kabuğu aynı `color`, `grain` ve `scale` denetimlerini kabul eder.

### Mermer

`Material.marble` yumuşak damarlı taş çizer. `color` ve `vein` varsayılan olarak
Adwaita `light1` ve `light5` değerlerini alır. `contrast` damar belirginliğini
0 ile 1 arasında ayarlar ve varsayılan değeri 0,35'tir. `scale` desen boyutunu
0,01 ile 100 arasında belirler; daha büyük değerler daha geniş aralıklar sağlar.
Kutu hareket ettikçe veya döndükçe damarlar kutuya sabit kalır.

```ebi-demo-open
let cool = Material.marble(color = Color("blue1"), vein = Color("blue5"), contrast = 0.65)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-128 rounded-8 material={Material.marble()}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Blue marble</Text>
        <Box w-full h-128 rounded-8 material={cool}/>
    </Box>
</Box>
```

### Taramalar

`Material.hatches` kutunun dolgusu üzerine birbiriyle kesişen ince mürekkep
çizgisi demetleri çizer. Varsayılan ayar, `45deg` civarında değişen yönlerde
her 100 puntoya 0,45 punto genişliğinde 50 çizgi yerleştirir. Aralığı ayarlamak
için `density`, kalınlığı ayarlamak için `width` ve demetleri ölçeklendirmek
için `length` değerini değiştirin. `roughness` çizgi yönlerini 0 ile 1 arasında
çeşitlendirir. Tek bir yön kümesi için `crosshatch = false` ayarlayın.

```ebi-demo-open
let ink = Color("dark4").alpha(72%)
<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-128 rounded-8 fill="light2" material={Material.hatches(color = ink)}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">One main angle</Text>
        <Box w-full h-128 rounded-8 fill="light2"
            material={Material.hatches(color = ink, crosshatch = false)}/>
    </Box>
</Box>
```

## Dalgalanma efektleri

`box.ripple()` bir kutu üzerinde geçici bir basma dalgası oynatır. Varsayılan
olarak merkez olan `origin` noktasından başlar. Sol üst için `[0, 0]`, sağ alt
için `[1, 1]` kullanın. Rengi değiştirmek için `tint` ayarlayın ve kenar
parıltılarını kaldırmak için `grain=0` kullanın.

Varsayılan olarak Android'in `fast_out_slow_in` basma ve doğrusal bırakma
eğrisiyle `825ms` sürer. Her iki aşamayı ölçeklendirmek için `duration`
ayarlayın veya tüm efekt boyunca dalgayı denetlemek için `ease` sağlayın.
Yumuşatma, `"linear"` gibi bir ad ya da normalleştirilmiş zamanı 0'dan 1'e
dalga ilerlemesine eşleyen skaler bir [Eğri](../types/curves.md) olabilir.

## Kaydırma

Alt öğeleri kırpmak ve kaydırma konumunu canlandırmak için bir `Box` üzerinde
`overflow` (veya `overflow_x` ve `overflow_y`) ayarlayın:

- `"auto"` — içerik taştığında kaydırma çubuğu göster
- `"scroll"` — kaydırma çubuğunu her zaman göster
- `"hidden"` — içeriği kırp ve programatik olarak kaydır
- `"visible"` — alt öğelerin kutunun dışına taşmasına izin ver (her iki eksen de `"visible"` olmalıdır)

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

Her iki eksen için `to`, tek bir eksen için `x` veya `y` ya da [Kod](../code.md)
ile `line` / `range` kullanın (satır numaraları 1'den başlar). Birden fazla
görünümde `scroll={offset}` ayarlayın ve bunları eşzamanlı kaydırmak için
`offset` değerini `animate(...)` ile canlandırın.
