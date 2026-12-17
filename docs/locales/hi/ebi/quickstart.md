# त्वरित शुरुआत

Ebi (**Expression-based Interpreter**) प्रोसीजरल मोशन ग्राफ़िक्स और प्रॉपर्टी एक्सप्रेशन के लिए Shrimply की भाषा है।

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

## Shrimply में उपयोग करें

स्क्रिप्ट को `hello.ebi` के रूप में सहेजें और इसे वीडियो ट्रैक पर ड्रैग करें। फ़ाइल सहेजने पर क्लिप अपने-आप रीलोड हो जाती है, और रिफ़्लेक्टेड इनपुट इंस्पेक्टर में दिखाई देते हैं। टर्मिनल से सीन जाँचने या रेंडर करने के लिए, [Ebi CLI](cli.md) देखें।

## आगे क्या पढ़ें

1. [सिंटैक्स](syntax.md), [वेरिएबल](variables.md), [फ़ंक्शन](functions.md) और [डेटा प्रकार](types.md): भाषा की मूल बातें, रिएक्टिव सिग्नल, क्षमताएँ, संग्रह, DataFrame, SQL और वक्र।
2. [Box और लेआउट](layout.md): फ़्लेक्स लेआउट, स्टाइल यूटिलिटी, स्क्रॉलिंग, [टेक्स्ट और फ़ॉन्ट](layout/text.md), [कोड](code.md) और [गणित (TeX)](layout/tex.md)।
3. [रंग और ग्रेडिएंट](graphics.md): अनुभवात्मक रंग स्थान, रैखिक ग्रेडिएंट, [सामग्री और प्रभाव](graphics/materials-and-effects.md), [टेक्सचर](graphics/textures.md) और [GPU शेडर](graphics/shaders.md)।
4. [आकृतियाँ, मीडिया और सीन](elements.md) और [चार्ट और प्लॉट](charts.md): वेक्टर पथ, आइकन, चित्र, वीडियो, 2D/3D कैमरे और वैज्ञानिक/सांख्यिकीय प्लॉट।
5. [एनीमेशन](animation.md) और [प्रॉपर्टी एक्सप्रेशन](expressions.md): समय-आधारित लेआउट, नैरेशन क्यू, आकृति मॉर्फ़िंग और Shrimply क्लिप प्रॉपर्टी को नियंत्रित करना।
