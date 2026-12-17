# मटेरियल और इफ़ेक्ट्स

`material=...` के साथ किसी [`Box`](../layout.md) को भौतिक या प्रोसीजरल फ़िनिश दें,
या `effects=[...]` के साथ विज़ुअल लेयर्स पर पोस्ट-रेंडर GPU पिक्सेल समायोजन जोड़ें।

## सरफेस मटेरियल

एक `Box` अपने लेआउट और कॉर्नर एट्रिब्यूट्स के साथ एक `Material` स्वीकार करता है
(चिकने स्क्वर्कल कोनों के लिए `corner_style="continuous"` का उपयोग करें):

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
let glass = Material.glass(blur=4pt, refraction=14pt, tint=Color("yellow1").alpha(24%))
let highlight = sheen(sweep=sweep, shade=Color("dark4"), shine=Color("blue1"))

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
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous"
            material={Material.marble(color=Color("green1"), vein=Color("green5"), contrast=0.65)}/>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader=highlight)}/>
    </Box>
</Box>

animate(progress, to=1, duration=1.8s, ease="linear")
wait(350ms)
```

| मटेरियल | पैरामीटर और व्यवहार |
| --- | --- |
| `Material.glass(blur?, refraction?, tint?)` | उसी लेयर में पहले से बने चित्र को अपवर्तित और धुंधला करता है, साथ ही एक प्रकाशित किनारा और बेवेल देता है जो बैकड्रॉप की चमक पर प्रतिक्रिया करते हैं (`blur` और `refraction` पॉइंट्स में; `tint` का अल्फ़ा टिंट की तीव्रता तय करता है)। |
| `Material.paper(color?, grain?, scale?, seed?)` | बारीक रेशे और हल्का ग्रेडिएंट नॉइज़ (`grain` `0..1` में, `scale` `0.01..100` में)। पूर्णांक `seed` निश्चित रूप से दोहराते हैं; दशमलव `seed` पड़ोसी पैटर्न के बीच क्रॉसफ़ेड करते हैं। |
| `Material.eggshell(color?, grain?, scale?)` | दानेदार मैट फ़िनिश जिसके दाने के नीचे हल्का टोनल बदलाव होता है; यह `paper` के साथ `color`, `grain`, और `scale` साझा करता है। |
| `Material.marble(color?, vein?, contrast?, scale?)` | हल्की नसों वाला पत्थर (`color` और `vein` डिफ़ॉल्ट रूप से `light1` और `light5` होते हैं; `contrast` `0..1` में, डिफ़ॉल्ट `0.35`; `scale` `0.01..100` में)। |
| `Material.hatches(color?, density?, angle?, width?, crosshatch?, length?, roughness?)` | बॉक्स के `fill` के ऊपर खींचे गए स्याही के स्ट्रोक्स के ओवरलैपिंग बंडल (डिफ़ॉल्ट: प्रति 100pt पर `50` स्ट्रोक, `0.45pt` चौड़ाई, लगभग `45deg`; `roughness` `0..1` में; `crosshatch=false` केवल एक मुख्य दिशा रखता है)। |
| `Material.shader(shader)` | बॉक्स की सतह पर एक [2D पिक्सेल शेडर](shaders.md#2d-pixel-shaders) (`ShaderContext -> Color`) का मूल्यांकन करता है, और बाउंड `sig` आर्ग्यूमेंट्स बदलने पर लाइव अपडेट होता है। |

### पेपर, एगशेल और हैचेस

सतह की फ़िनिश अपने `Box` के साथ जुड़ी रहती हैं जब वह खिसकता या घूमता है:

```ebi-demo-open
let blue = Color("blue1")
mut seed = 0
sig animated_paper = Material.paper(color=blue, seed=seed)
let ink = Color("dark4").alpha(72%)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Animated paper</Text>
        <Box w-full h-134 rounded-6 material={animated_paper}/>
    </Box>
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-134 rounded-6 material={Material.eggshell(color=blue)}/>
    </Box>
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-134 rounded-6 fill="light2" material={Material.hatches(color=ink)}/>
    </Box>
</Box>

animate(seed, to=2, duration=2.4s, ease="linear")
animate(seed, to=0, duration=2.4s, ease="linear")
```

## GPU पिक्सेल इफ़ेक्ट्स

[`Image`](../elements/media.md), [`Video`](../elements/media.md#video), `Material`-आधारित `Box`,
या पूरी [`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry) लेयर पर `effects=[...]` में
अधिकतम आठ `Effect` मान पास करें। इफ़ेक्ट्स GPU पर सूची के क्रम में चलते हैं और लाइव सिग्नल स्वीकार करते हैं:

```ebi-demo-open
let base = Material.marble(color=Color("blue1"), vein=Color("blue5"), contrast=0.75)
mut stops = 0

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Color correction</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.color_correction(exposure=stops, hue=40deg * stops)]}/>
    </Box>
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Duotone</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.duotone(shadow=Color("dark5"), highlight=Color("orange2"))]}/>
    </Box>
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Posterize</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.posterize(levels=5)]}/>
    </Box>
</Box>

animate(stops, to=1.1, duration=1.5s, ease="smootherstep")
animate(stops, to=0, duration=1.5s, ease="smootherstep")
```

| इफ़ेक्ट | पैरामीटर |
| --- | --- |
| `Effect.color_correction(...)` | `exposure` (स्टॉप्स, डिफ़ॉल्ट `0`), `gamma` (`1`), `temperature`, `tint`, `brightness`, `contrast`, `hue` (`Angle`, `0deg`), `saturation` (`1`), `value` (`1`). |
| `Effect.invert(amount=1)` | उल्टे (इनवर्टेड) RGB चैनलों की ओर ब्लेंड करता है (`0..1`)। |
| `Effect.posterize(levels=6)` | रंग चैनलों को अलग-अलग स्तरों (बैंड्स) में क्वांटाइज़ करता है। |
| `Effect.duotone(shadow, highlight)` | ल्यूमिनेंस को दो `Color` एंडपॉइंट्स के बीच मैप करता है। |
| `Effect.threshold(threshold=0.5, low, high)` | ल्यूमिनेंस सीमा पर पिक्सेल को `low` और `high` रंगों में विभाजित करता है। |
| `Effect.channel_mixer(red, green, blue)` | 3-तत्वों वाली `[r, g, b]` वेट सूचियों से RGB आउटपुट चैनलों को रीमैप करता है। |
