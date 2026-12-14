# Hızlı Başlangıç

Ebi (**Expression-based Interpreter**), Shrimply'nin prosedürel hareketli grafikler
ve özellik ifadeleri için dilidir.

```ebi-demo-open
let remote_fonts = reflect(false, label="Remote font")
let sans = remote_fonts ? Font(["Noto Sans JP", "sans-serif"]) : Font(["sans-serif"])
let greeting = reflect("Hello World")
let title = <Text font={sans} font_size={72pt} font_weight={650} fill="light1">{greeting}</Text>

let seed = 51

fn launch_position(rng: Random): List<Percent, 2> {
    let side = rng.choose(0, [-1, 1])
    let x = rng.integer(1, min = 30, max = 55) * 1%
    let offscreen_y = 120%
    return [side * x, offscreen_y]
}

let blue_rng = Random(seed)
let orange_rng = Random(seed + 1)
let paper_rng = Random(seed + 2)
let green_rng = Random(seed + 3)
let eggshell_rng = Random(seed + 4)
let blue_start = launch_position(blue_rng)
let orange_start = launch_position(orange_rng)
let paper_start = launch_position(paper_rng)
let green_start = launch_position(green_rng)
let eggshell_start = launch_position(eggshell_rng)

let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("blue1").alpha(32%))
let paper = Material.paper(color = Color("light2"), grain = 0.7)
let eggshell = Material.eggshell(color = Color("purple1"))
let marble = Material.marble(color = Color("green1"), vein = Color("green5"), contrast = 0.65, scale = 0.7)
let hatches = Material.hatches(color = Color("orange5").alpha(80%))
let rest_radius = 40pt
mut tonal_radius = rest_radius
let blue = <Box position={blue_start} w-126 h-126 rounded-32 corner_style="continuous" material={glass}
    x_align={Align.Center} y_align={Align.Center}/>
let orange = <Box position={orange_start} w-150 h-84 radius={tonal_radius}
    fill="orange1" material={hatches} rotation={-24deg} x_align={Align.Center} y_align={Align.Center}/>
let sheet = <Box position={paper_start} w-114 h-66 rounded-2 material={paper}
    rotation={24deg} x_align={Align.Center} y_align={Align.Center}/>
let green = <Box position={green_start} w-96 h-96 rounded-full material={marble}
    x_align={Align.Center} y_align={Align.Center}/>
let painted = <Box position={eggshell_start} w-92 h-68 rounded-10 material={eggshell}
    x_align={Align.Center} y_align={Align.Center}/>

let shapes = [painted, orange, sheet, green]
shapes.fade_out(duration = 0s)
# Draw the lens above the shapes and keep the title above the lens.
blue.fade_out(duration = 0s)

title.write(duration = 800ms)
wait(550ms)
title.edit("Hello Ebi!", animation = "type", duration = 550ms)

wait(100ms)
if remote_fonts {
    let fonts = [
        Font(["Lobster", "sans-serif"]),
        Font(["Playfair Display", "serif"]),
        Font(["Bricolage Grotesque", "sans-serif"]),
        Font(["Rubik", "sans-serif"])
    ]
    for font in fonts {
        title.edit(font = font)
        wait(100ms)
    }
    title.edit(font = sans)
} else {
    wait(400ms)
}
wait(80ms)

let longest_flight = 880ms
let stagger = 80ms

fn toss(shape: Element, start: List<Percent, 2>, rng: Random, delay: Duration): Animation {
    let flight = rng.integer(3, min = 720, max = longest_flight / 1ms) * 1ms
    let end_x = -start[0] * rng.integer(4, min = 7, max = 11) / 10
    let apex = rng.number(5, min = -32%, max = -15%)
    let turn = rng.number(6, min = -100deg, max = 100deg)
    # Short time handles leave more of the flight near the apex.
    let distance = end_x - start[0]
    let handle_time = flight / 16
    let lift = (apex - start[1]) * 4 / 3
    let path = Curve(keys = [
        Keyframe(time = 0s, value = start, tangents = "manual",
            handle_out = {
                time = handle_time,
                value = [distance / 4, lift]
            }),
        Keyframe(time = flight, value = [end_x, start[1]], tangents = "manual",
            handle_in = {
                time = -handle_time,
                value = [-distance / 8, lift]
            })
    ])
    return <Animation offset={delay}>
        {shape.fade_in(duration = 0s)}
        {shape.move_to(path)}
        {shape.rotate_to(turn, duration = flight, ease = "linear")}
        <Animation offset={flight}>
            {shape.fade_out(duration = 0s)}
        </Animation>
    </Animation>
}

<Animation duration={longest_flight + 3 * stagger}>
    {toss(painted, eggshell_start, eggshell_rng, 0ms)}
    {toss(orange, orange_start, orange_rng, stagger)}
    {toss(sheet, paper_start, paper_rng, 2 * stagger)}
    {toss(green, green_start, green_rng, 3 * stagger)}
    {toss(blue, blue_start, blue_rng, 2 * stagger)}
    <Animation offset={stagger} flow="sequence">
        {animate(tonal_radius, to = 12pt, duration = 230ms)}
        {animate(tonal_radius, to = rest_radius, duration = 430ms)}
    </Animation>
</Animation>
wait(290ms)
title.uncreate(duration = 700ms)
wait(200ms)
```

## Deneme alanında deneyin

- Açılış metnini değiştirmek için **Greeting** denetimini kullanın veya
  `title.edit("Hello Ebi!", ...)` içindeki değiştirme dizesini düzenleyin.
- Başlık üzerinde web yazı tiplerini indirmek ve aralarında geçiş yapmak için
  **Remote font** seçeneğini açıp kapatın.
- Tekrarlanabilir farklı bir fırlatma yönleri, yaylar ve dönüşler kümesi oluşturmak
  için `seed` değerini değiştirin.
- Mavi merceğin arkasından geçen şekilleri ne kadar güçlü renklendirdiğini değiştirmek
  için `glass` içindeki `Color("blue1").alpha(32%)` alfa değerini ayarlayın.

## Bu sahne neler kullanır

- **Yansıtılan girişler ve animasyonlu değişkenler:** `reflect(...)`, deneme alanına
  ve Shrimply'nin denetçisine **Remote font** (açık bir `label` ile) ve
  **Greeting** (`greeting` değişken adından otomatik olarak etiketlenir) girişlerini
  sunar; `mut tonal_radius` ise turuncu şeklin köşe yarıçapını havadayken yönetir.
  Bkz. [Değişkenler](variables.md).
- **Belirlenimci rastgelelik:** `Random(seed)` oluşturmalar arasında tekrarlanabilir
  konumlar, süreler ve döndürmeler üretir. Bkz. [Rastgele değerler](types.md#random-values).
- **Öğeler ve yüzey materyalleri:** `<Text>` ve `<Box>` öğeleri XML etiketi
  sözdizimini `Material.glass`, `Material.hatches`, `Material.paper`,
  `Material.eggshell` ve `Material.marble` ile birleştirir. Bkz.
  [Yüzey materyalleri](elements/box.md#surface-materials).
- **Eğriler ve zaman çizelgesi bileşimi:** `toss(...)`, `Keyframe` öğelerinden oluşan
  el ile teğetli bir `Curve` oluşturur ve sabit bir pencere üzerinde paralel olarak
  kademelendirilen yeniden kullanılabilir bir `<Animation>` grubu döndürür. Bkz.
  [Eğriler](types/curves.md) ve [Animasyon](animation.md).

## Shrimply'de kullanma

Betiği `hello.ebi` olarak kaydedin ve bir video izinin üzerine sürükleyin. Dosyayı
kaydetmek klibi otomatik olarak yeniden yükler ve yansıtılan girişler denetçide
görünür. Sahneleri terminalden denetlemek veya işlemek için bkz. [Ebi CLI](cli.md).

## Sonraki adımlar

1. [Sözdizimi](syntax.md) — deyimler, koşullular, `match`, döngüler, modüller ve XML etiketi çağrıları.
2. [Değişkenler](variables.md) — `let`, `mut`, `sig` ve `reflect(...)` girişleri.
3. [Fonksiyonlar](functions.md) — yetenekler, kısmi uygulama, korumalı tümceler ve GPU fonksiyonları.
4. [Veri Türleri](types.md) — birimler, koleksiyonlar, DataFrame'ler, SQL, renkler, eğriler ve dokular.
5. [Öğeler](elements.md) ve [Animasyon](animation.md) — düzen, medya, grafikler, 3B sahneler ve zaman çizelgesi bileşimi.
