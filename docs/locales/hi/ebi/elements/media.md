# इमेज और वीडियो

बिटमैप, SVG, प्रोसीजरल [टेक्सचर](../graphics/textures.md), या [2D पिक्सेल शेडर](../graphics/shaders.md#2d-pixel-shaders) प्रदर्शित करने के लिए `<Image>` का उपयोग करें, किसी सीन के भीतर वीडियो क्लिप की परतें लगाने के लिए `<Video>` का उपयोग करें, और स्कैन करने योग्य ISO/IEC 18004 QR कोड रेंडर करने के लिए `<QrCode>` का उपयोग करें। तीनों गोलाकार क्लिपिंग, `fit` मोड और प्रति-लेयर [GPU पिक्सेल `Effect`](../graphics/materials-and-effects.md#gpu-pixel-effects) का समर्थन करते हैं।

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

**Inochi2D**

Ebi फ़ाइल के बगल में एक स्थानीय `.inp` या `.inx` रखें। अपने रिग से सटीक पैरामीटर और भौतिकी नोड नामों का उपयोग करें। निम्नलिखित उदाहरण सिर को घुमाता है, सभी भौतिकी ड्राइवरों को मुक्त करता है, फिर उन्हें पुनरारंभ करता है।

```ebi
let avatar = <Inochi2D src="Aka.inx" width={480pt} height={480pt}
    keys={[
        {at: 0s, name: "Head:: Yaw-Pitch", x: -0.7, y: 0},
        {at: 1s, name: "Head:: Yaw-Pitch", x: 0.7, y: 0}
    ]}
    switches={[
        {at: 800ms, node: "*", enabled: false},
        {at: 1500ms, node: "*", enabled: true}
    ]} />
Animation(children=[avatar])
wait(2s)
```

समय एलिमेंट की प्लेबैक क्लॉक का अनुसरण करते हैं। मान रिग की पैरामीटर श्रेणियों का उपयोग करते हैं। एक-आयामी पैरामीटर के लिए `y` को शून्य पर सेट करें। प्रत्येक ट्रैक अपने डिफ़ॉल्ट से रैखिक रूप से इंटरपोलेट करता है और अपनी अंतिम कुंजी को बनाए रखता है। जब तक आप `physics={false}` सेट नहीं करते, भौतिकी सक्षम रहती है। केवल उस ड्राइवर को नियंत्रित करने के लिए `*` को ड्राइवर के नाम से बदलें। अंतिम लागू स्विच प्रभावी होता है। अक्षम होने पर, ड्राइवर अपने लक्ष्य पैरामीटर को सीधे एनिमेशन के लिए उपलब्ध छोड़ देता है।

रेंडरर PNG और TGA टेक्सचर, पार्ट्स, कंपोज़िट्स, मेश ग्रुप और सरल पेंडुलम भौतिकी का समर्थन करता है। यह आउटपुट आकार पर विकृत मेश को फिर से ड्रॉ करता है। एम्बेडेड मॉडल एनिमेशन और BC7 टेक्सचर समर्थित नहीं हैं।

## QR कोड

किसी सीन में सीधे स्पष्ट, स्कैन करने योग्य ISO/IEC 18004 QR कोड रखने के लिए `<QrCode>` का उपयोग करें, या कम्पोज़िटिंग, फ़िल्टर या 3D मटेरियल के लिए इसे `Texture` के रूप में जेनरेट करने हेतु [`Texture.qr_code`](../graphics/textures.md#creating-and-loading-textures) का उपयोग करें।

```ebi-demo-open
mut hue = 220deg
sig accent = Oklch(0.32, 0.14, hue)
let qr = <QrCode data="https://shrimply.dev" ec="H" dark={accent} light="light1"
    width={148pt} rounded-lg x_align={Align.Center} y_align={Align.Center}/>

qr
animate(hue, to=340deg, duration=1.8s, ease="smootherstep")
animate(hue, to=220deg, duration=1.8s, ease="smootherstep")
```

```ebi-signature
QrCode(
    data: String,
    ec: "L" | "M" | "Q" | "H" = "M",
    quiet_zone: Number = 4,
    dark: Color = Color("#000000"),
    light: Color = Color("#ffffff"),
    module_size: Number = 1,
    version?: Number,
    mask?: Number,
    boost_ec: Bool = false,
    fit: "contain" | "fill" | "cover" = "contain"
): Element
```

| `ec` | रिकवरी क्षमता | सामान्य उपयोग |
| --- | --- | --- |
| `"L"` | ~7% | जब प्रिंट या डिस्प्ले का कॉन्ट्रास्ट साफ़ हो, तब सबसे छोटा सिंबल। |
| `"M"` | ~15% (डिफ़ॉल्ट) | घनत्व और मजबूती का सामान्य संतुलन। |
| `"Q"` | ~25% | नॉइज़ या छोटे स्क्रीन आकार के लिए अधिक सहनशीलता। |
| `"H"` | ~30% | अधिकतम रिडंडेंसी, केंद्र में बैज या लोगो ओवरले करने के लिए उपयोगी। |

- `quiet_zone` मॉड्यूल में हल्के बॉर्डर की चौड़ाई सेट करता है (डिफ़ॉल्ट `4`, बिना बॉर्डर के लिए `0`)।
- `dark` और `light` कोई भी `Color` स्वीकार करते हैं (या XML टैग में `dark="blue5"` और `light="transparent"` जैसे शॉर्टहैंड कलर स्ट्रिंग)।
- `module_size` प्रत्येक वर्गाकार मॉड्यूल का पिक्सेल आकार सेट करता है (डिफ़ॉल्ट `1`, जो नियरेस्ट-नेबर सैंपलिंग के साथ स्पष्ट रूप से स्केल होता है)।
- स्वचालित न्यूनतम आकार और इष्टतम मास्क चयन के लिए `version` (`1..40`) और `mask` (`0..7`) को छोड़ दें; यदि चुने गए संस्करण में फ़िट हो सके तो एरर करेक्शन को स्वतः अपग्रेड करने के लिए `boost_ec=true` (या टैग में केवल `boost_ec`) पास करें।
- `fit` का डिफ़ॉल्ट `"contain"` है ताकि गैर-वर्गाकार सीमाओं के भीतर मॉड्यूल वर्गाकार बने रहें।
- सभी QR विकल्प रिएक्टिव सिग्नल स्वीकार करते हैं और `Texture.qr_code` कैश साझा करते हैं।
