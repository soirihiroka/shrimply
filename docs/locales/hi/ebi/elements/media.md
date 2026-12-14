# इमेज और वीडियो

बिटमैप, SVG, या प्रोसीजरल [टेक्सचर](../types/textures.md) प्रदर्शित करने के लिए `<Image>`
का उपयोग करें, और किसी सीन में वीडियो क्लिप की लेयरिंग करने के लिए `<Video>` का उपयोग करें।
दोनों गोलाकार क्लिपिंग, `fit` मोड और प्रति-लेयर GPU `Effect` को सपोर्ट करते हैं।

```ebi-demo-open
let flowers = "https://cdn.jsdelivr.net/gh/mdn/shared-assets@bce59dcddb61940e27bb690b1298b1b311a4a7cf/videos/flower.mp4"
let insect = "https://upload.wikimedia.org/wikipedia/commons/0/04/Bumblebee_on_flowers.webm"
let speed: Number<0.25, 3, 0.05> = reflect(1, label="Playback speed")
mut intro = 0.0
mut split = 0.0
mut expand = 0.0
mut outro = 0.0

fn monochrome(amount: Number, red: Number, green: Number, blue: Number): List<Effect> {
    let luma = [0.2126, 0.7152, 0.0722] * amount
    let color = 1.0 - amount
    return amount == 0.0 ? [] : [Effect.channel_mixer(red=[color, 0, 0] + red * luma,
        green=[0, color, 0] + green * luma, blue=[0, 0, color] + blue * luma)]
}

let left = <Video src={flowers} width={100% - 52% * split} height={100% - 18% * split}
    position={[-25% * split, 0%]} radius={18pt * split} opacity={intro * (1.0 - expand)}
    effects={monochrome(split, 0.98, 0.67, 0.36)} fit="cover" offset={500ms} rate={speed} loop={true}/>
let right = <Video src={insect} width={48% + 52% * expand} height={82% + 18% * expand}
    position={[(76% - 51% * split) * (1.0 - expand), 0%]} radius={18pt * (1.0 - expand)} opacity={1.0 - outro}
    effects={monochrome(1.0 - expand, 0.35, 0.85, 0.98)} fit="cover" rate={speed} loop={true}/>

left
animate(intro, to=1.0, duration=650ms, ease="smootherstep")
wait(450ms)
right
animate(split, to=1.0, duration=1.2s, ease="spring")
wait(900ms)
animate(expand, to=1.0, duration=1.3s, ease="spring")
wait(700ms)
animate(outro, to=1.0, duration=650ms, ease="smootherstep")
wait(300ms)
```

[MDN से फूलों की क्लिप](https://github.com/mdn/shared-assets/tree/main/videos) और [Роман Рябенко द्वारा भँवरे की क्लिप, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm)।

## इमेज

`src` में एक `Texture`, स्थानीय इमेज पाथ, या HTTPS URL पास करें। `<Image>` उन सभी
[बिटमैप फ़ॉर्मैट को सपोर्ट करता है जिन्हें `Texture` डिकोड करता है](../types/textures.md#creating-and-loading-textures),
साथ ही SVG पाथ और URL को भी सपोर्ट करता है।

- आस्पेक्ट रेशियो बनाए रखने के लिए एक आयाम (`width` या `height`) सेट करें, या केंद्रित क्रॉप
  के लिए दोनों आयामों के साथ `fit="cover"` सेट करें।
- राउंडिंग (`radius`, `rounded-lg`, `rounded-full`) स्वयं इमेज को क्लिप करती है, जिसमें
  टेक्सचर और SVG भी शामिल हैं।

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

प्रदर्शित करने से पहले पिक्सेल को सीधे प्रोसेस करने के लिए, कोई [Texture](../types/textures.md)
लोड या क्रिएट करें, या किसी [GPU फ़ंक्शन](../functions.md#gpu-functions) से प्रोसीजरल
टेक्सचर रेंडर करें।

## वीडियो

`<Video>` क्लिप तब चलना शुरू होती है जब उसकी लेयर दिखाई देती है।

- `offset` सोर्स में शुरुआती टाइमस्टैम्प चुनता है।
- `rate` प्लेबैक गति को स्केल करता है (`1` सामान्य गति है, `0.5` आधी गति है)।
- `loop=true` क्लिप को दोहराता है; लूपिंग बंद होने पर, शेष लेयर के दौरान अंतिम फ़्रेम रुका
  रहता है।
- `Video` केवल वीडियो फ़्रेम रेंडर करता है—Shrimply में ऑडियो अलग से जोड़ें।
- स्थानीय क्लिप्स के लिए `.ebi` फ़ाइल के सापेक्ष पाथ का उपयोग करें। ब्राउज़र में रिमोट
  क्लिप्स के लिए एक सीकेबल HTTPS URL आवश्यक है जिसमें CORS सक्षम हो और `Content-Range`
  उपलब्ध कराया गया हो।

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

## GPU इफेक्ट्स

`effects` किसी `Image`, `Video`, या `Material`-आधारित `Box` के रेंडर होने के बाद क्रम से
GPU पिक्सेल इफेक्ट्स की एक सूची चलाता है। डेप्थ ऑर्डरिंग बनाए रखने के लिए पिक्सेल इफेक्ट्स को
पूरी [`Scene3D`](scene-3d.md) लेयर पर लागू करें।

```ebi
mut exposure = 0
<Image src={texture} width={60%}
    effects={[Effect.color_correction(exposure=exposure, saturation=0.8), Effect.posterize(levels=12)]}/>
animate(exposure, to=1, duration=1.4s, ease="smootherstep")
```

उपलब्ध इफेक्ट्स में `Effect.color_correction` (स्टॉप्स में `exposure`, कोण के रूप में
`hue`, और डिफ़ॉल्ट रूप से `1` मान वाले `gamma`/`saturation`/`value`), `invert`,
`posterize`, `duotone`, `threshold`, और `channel_mixer` शामिल हैं।
