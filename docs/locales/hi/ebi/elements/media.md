# इमेज और वीडियो

बिटमैप, SVG, प्रोसीजरल [टेक्सचर](../graphics/textures.md), या [2D पिक्सेल शेडर](../graphics/shaders.md#2d-pixel-shaders) प्रदर्शित करने के लिए `<Image>` का उपयोग करें, और किसी सीन के भीतर वीडियो क्लिप की परतें लगाने के लिए `<Video>` का उपयोग करें। दोनों गोलाकार क्लिपिंग, `fit` मोड और प्रति-लेयर [GPU पिक्सेल `Effect`](../graphics/materials-and-effects.md#gpu-pixel-effects) का समर्थन करते हैं।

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

[MDN से फ़्लावर क्लिप](https://github.com/mdn/shared-assets/tree/main/videos) और [Роман Рябенко द्वारा बम्बलबी क्लिप, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm)।

## इमेज

`src` में `Texture`, `ShaderTexture(...)`, `.ebi` फ़ाइल के सापेक्ष पथ, या HTTPS URL पास करें। `<Image>` SVG फ़ाइलों और URL के साथ-साथ [`Texture` द्वारा डीकोड किए जाने वाले सभी बिटमैप फ़ॉर्मेट](../graphics/textures.md#creating-and-loading-textures) स्वीकार करता है।

- आस्पेक्ट रेशियो बनाए रखने के लिए `width` या `height` में से कोई एक सेट करें, या केंद्रित क्रॉप के लिए `fit="cover"` के साथ दोनों सेट करें।
- कोनों की गोलाई (`radius`, `rounded-lg`, `rounded-full`) टेक्सचर, बिटमैप और SVG सभी को समान रूप से क्लिप करती है।

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

### SVG के एक हिस्से को एनिमेट करें

केवल उसी सबट्री को रेंडर करने के लिए `part="needle"` और बाक़ी सब कुछ रेंडर करने के लिए `exclude="needle"` का उपयोग करके किसी ड्रॉ करने योग्य SVG एलिमेंट या ग्रुप `id` (`#` के बिना) को लक्षित करें। दोनों लेयर SVG के viewBox, पैरेंट ट्रांसफ़ॉर्म, मास्क और क्लिप को सुरक्षित रखती हैं और इमेज फ़्रेम के केंद्र के चारों ओर घूमती हैं (जैसा कि इस [डायल SVG](../../img/ebi-dial.svg) में है):

```ebi-demo-open
let dial = "https://raw.githubusercontent.com/soirihiroka/shrimply/main/docs/source/img/ebi-dial.svg"
let hand = <Image src={dial} part="needle" width={180pt} rotation={-125deg}
    x_align={Align.Center} y_align={Align.Center}/>
<Image src={dial} exclude="needle" width={180pt} x_align={Align.Center} y_align={Align.Center}/>
hand.rotate_to(95deg, duration=1.6s, ease="smootherstep")
hand.rotate_to(35deg, duration=900ms)
wait(400ms)
hand.rotate_to(-125deg, duration=900ms, ease="smootherstep")
```

प्रत्येक `<Image>` मुख्य ड्रॉइंग ट्री में अधिकतम एक अद्वितीय `id` चुनता है (`<defs>` के भीतर के ID या अनुपस्थित/डुप्लिकेट ID तैयारी के समय विफल हो जाते हैं)।

## वीडियो

`<Video>` लेयर टाइमलाइन पर माउंट होते ही चलना शुरू हो जाती है:

- `offset` स्रोत मीडिया में प्रारंभिक टाइमस्टैम्प चुनता है।
- `rate` प्लेबैक गति को स्केल करता है (`1` सामान्य गति है, `0.5` आधी गति है)।
- `loop=true` लगातार दोहराता है; `false` होने पर अंतिम फ़्रेम रुका रहता है।
- `<Video>` केवल विज़ुअल फ़्रेम रेंडर करता है; साउंडट्रैक ऑडियो को Shrimply में एक ऑडियो ट्रैक पर रखें।
- ब्राउज़र में रिमोट क्लिप के लिए CORS सक्षम और `Content-Range` एक्सपोज़्ड के साथ एक सीकेबल HTTPS URL आवश्यक है।

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```
