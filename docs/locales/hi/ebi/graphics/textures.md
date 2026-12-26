# टेक्सचर

`Texture` एक अपरिवर्तनीय (immutable) 2D पिक्सेल बफ़र है जिसे आप कोड से बना सकते हैं,
स्थानीय पथ या URL से लोड कर सकते हैं, QR कोड से जेनरेट कर सकते हैं,
[GPU शेडर](shaders.md#2d-pixel-shaders) के साथ GPU पर सिंथेसाइज़ कर सकते हैं,
सिग्नल के साथ रिएक्टिव रूप से प्रोसेस कर सकते हैं, और
[`Image`](../elements/media.md) तत्व में प्रदर्शित कर सकते हैं।

```ebi-demo-open
let tile = Texture(size=[2,2], pixels=[Color("blue5"), Color("orange3"), Color("orange3"), Color("blue5")])
let texture = tile.resize(size=[24,24], filter="nearest").tile(size=[72,72])
mut hue = 0deg
sig processed = texture.hue(hue)
<Image src={texture} width={124pt} position={[-90pt,0pt]}/>
<Image src={processed} width={124pt} position={[90pt,0pt]}/>
animate(hue, to=120deg, duration=1.6s, ease="smootherstep")
animate(hue, to=0deg, duration=1.6s, ease="smootherstep")
```


## टेक्सचर बनाना और लोड करना

```ebi-signature
read<Texture>(path: String): Texture
Texture(size: List<Number, 2>, pixels?: List<Color>, fill?: Color): Texture
Texture.qr_code(data: String, ec: "L" | "M" | "Q" | "H" = "M", quiet_zone: Number = 4, dark: Color = Color("#000000"), light: Color = Color("#ffffff"), module_size: Number = 1, version?: Number, mask?: Number, boost_ec: Bool = false): Texture
```

`read<Texture>` या तो `.ebi` फ़ाइल के सापेक्ष पथ (जैसे `"images/earth.jpg"`) या
HTTPS URL स्वीकार करता है (ब्राउज़र में सर्वर को CORS की अनुमति देनी होगी)। समर्थित बिटमैप फ़ॉर्मैट: PNG, JPEG, AVIF, WebP, HEIF/HEIC, JPEG XL, GIF, BMP, TIFF,
ICO, Radiance HDR, OpenEXR, DDS, Netpbm (PBM, PGM, PPM, PAM), Farbfeld और TGA।
एनिमेटेड छवियाँ अपना डिफ़ॉल्ट या पहला फ़्रेम लोड करती हैं।

पंक्ति-प्रमुख (row-major) क्रम में `pixels` पास करें या ठोस रंग के लिए `fill` पास करें
(डिफ़ॉल्ट रूप से पारदर्शी)।

```ebi
let photo = read<Texture>("images/earth.jpg")
<Image src={photo.grayscale()} width={170pt} height={170pt} fit="cover" rounded-lg/>
```

`Texture.qr_code` UTF-8 टेक्स्ट को मानक ISO/IEC 18004 QR कोड `Texture` में
एन्कोड करता है। `ec` (`"L"`, `"M"`, `"Q"`, या `"H"`), `quiet_zone` बॉर्डर मॉड्यूल
(डिफ़ॉल्ट `4`), `dark`/`light` रंग, वैकल्पिक निश्चित `version` (`1..40`) और `mask`
(`0..7`), तथा `boost_ec` चुनें। डिफ़ॉल्ट `module_size=1` पर, प्रत्येक पिक्सेल एक QR
मॉड्यूल होता है—इसलिए `.size()` और `.pixel([x, y])` सीधे मॉड्यूल पढ़ते हैं और
`<Image>` / [`<QrCode>`](../elements/media.md#qr-code) इसे स्पष्ट रूप से स्केल
करते हैं। केंद्र में बैज कम्पोज़िट करते समय या पिक्सेल फ़िल्टर लागू करते समय
`module_size` बढ़ाएँ:

```ebi
let qr = Texture.qr_code(
    "https://shrimply.dev",
    ec="H",
    dark=Color("#111111"),
    light=Color("#ffffff"),
    module_size=8,
)
let [w, h] = qr.size()
let badge = Texture(size=[40, 40], fill=Color("blue3"))
<Image src={qr.composite(over=badge, at=[(w - 40) / 2, (h - 40) / 2])} width={160pt} rounded-lg/>
```

## ज्यामिति और फ़िल्टर

```ebi-signature
texture.size(): List<Number, 2>
texture.pixel(at: List<Number, 2>): Color
texture.sample(uv: List<Number, 2>, repeat_x: Bool = false): List<Number, 4>
texture.crop(min: List<Number, 2>, size: List<Number, 2>): Texture
texture.resize(size: List<Number, 2>, filter: "nearest" | "triangle" | "catmull-rom" | "gaussian" | "lanczos3" = "lanczos3"): Texture
texture.flip(axes: "x" | "y" | "xy" = "x"): Texture
texture.rotate(angle: Angle = 90deg, expand: Bool = true, filter: "nearest" | "triangle" = "triangle", fill: Color = Color("transparent")): Texture
texture.pad(size: List<Number, 2>, at?: List<Number, 2>, fill: Color = Color("transparent")): Texture
texture.tile(size: List<Number, 2>): Texture
texture.blur(radius: Number = 2): Texture
texture.sharpen(radius: Number = 2, amount: Number = 1, threshold: Number = 0): Texture
```

निर्देशांक पिक्सेल में होते हैं। `crop` और `pixel` के लिए गैर-ऋणात्मक पूर्णांक आवश्यक
हैं, `pad` डिफ़ॉल्ट रूप से केंद्र में रखता है, घूर्णन (rotation) दक्षिणावर्त होता है,
और फ़िल्टरिंग रैखिक प्रकाश (linear light) में अल्फ़ा को प्रोसेस करती है।

`sample` सामान्यीकृत निर्देशांकों का उपयोग करता है जहाँ `[0, 0]` ऊपर-बाएँ कोने पर होता
है और स्ट्रेट-अल्फ़ा रैखिक RGBA को द्विरैखिक (bilinearly) रूप से इंटरपोलेट करता है।
HDR छवियाँ 1 से अधिक RGB मान लौटा सकती हैं। पैनोरमा के जोड़ (seam) पर रैप करने के लिए
`repeat_x=true` सेट करें। ऊर्ध्वाधर निर्देशांक किनारे पर क्लैंप हो जाता है। GPU पर
टेक्सचर का सैंपल लेने के लिए उन्हें
[मेश फ़्रैगमेंट शेडर](shaders.md#3d-mesh-shaders) के पैरामीटर के रूप में
बाइंड करें। एक फ़्रैगमेंट फ़ंक्शन अधिकतम चार अलग-अलग टेक्सचर का उपयोग कर सकता है।

समय के साथ फ़िल्टर पैरामीटर को एनिमेट करने के लिए एक सिग्नल पास करें:

```ebi
let pattern = tile.resize(size=[12,12], filter="nearest").tile(size=[72,72])
mut radius = 0
sig filtered = pattern.blur(radius=radius)
<Image src={filtered} width={162pt}/>
animate(radius, to=4, duration=1.4s, ease="smootherstep")
```

## रंग, मास्क और कम्पोज़िटिंग

```ebi-signature
texture.grayscale(): Texture
texture.invert(): Texture
texture.brightness(factor: Number = 1): Texture
texture.contrast(factor: Number = 1): Texture
texture.saturation(factor: Number = 1): Texture
texture.hue(angle: Angle): Texture
texture.blend(other: Texture, amount: Number = 0.5, space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab"): Texture
texture.composite(over: Texture, at: List<Number, 2> = [0, 0], mode: String = "normal", opacity: Number = 1): Texture
texture.mask(mask: Texture, channel: "alpha" | "luma" = "alpha"): Texture
texture.with_alpha(alpha: Number | Texture, channel: "alpha" | "luma" = "alpha"): Texture
texture.cutout(threshold: Number = 0.5): Texture
texture.draw(content: Element): Texture
```

- गुणक (factors) गैर-ऋणात्मक होते हैं (`1` चैनल को अपरिवर्तित रखता है)।
- `blend` के लिए समान आयाम आवश्यक हैं और यह [`Color.mix`](../graphics.md#mixing-colors) के
  समान रंग स्थानों का उपयोग करता है।
- `mask` समान आकार के मास्क टेक्सचर (`channel="alpha"` या `"luma"`) का उपयोग करके
  अल्फ़ा को गुणा करता है, `with_alpha` अल्फ़ा को प्रतिस्थापित करता है, और `cutout`
  बाइनरी अल्फ़ा उत्पन्न करता है।
- `composite` किसी भी आकार के टेक्सचर को चिह्नित (signed) पिक्सेल ऑफ़सेट पर ओवरले
  करता है और उसे आधार सीमाओं तक क्लिप कर देता है।
- `draw` Ebi के WebGPU रेंडरर के साथ 2D `Element` स्नैपशॉट को बेक करता है (SVG के
  बजाय बिटमैप या Ebi आकृतियों का उपयोग करें, और `ShaderTexture` को एक स्पष्ट `size`
  दें):

```ebi
let mask = Texture(size=[96,96]).draw(
    <Box w-54 h-54 rounded-full fill="white" x_align={Align.Center} y_align={Align.Center}/>
)
let accent = Texture(size=[24,24], fill=Color("orange3")).with_alpha(alpha=0.8)
let layered = pattern.mask(mask=mask).composite(over=accent, at=[56,56])
```

सभी `Texture` विधियाँ अपरिवर्तनीय मान लौटाती हैं और सिग्नल स्वीकार करती हैं। छवियाँ,
SVG, वीडियो, `<QrCode>` एलिमेंट और प्रति-लेयर GPU `Effect` प्रदर्शित करने के लिए
[छवि और वीडियो](../elements/media.md) देखें।
