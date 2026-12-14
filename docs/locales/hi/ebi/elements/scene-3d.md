# Scene3D

3D ऑब्जेक्ट्स को साझा कैमरा और डेप्थ बफ़र देने के लिए उन्हें `Scene3D` के अंदर रखें।
परिणामी लेयर को कैनवास में बिल्कुल `Box` जैसे ही लेआउट और एनीमेशन नियंत्रणों के साथ रखें।

```ebi-demo-open
let block = Cube(84pt, fill=Color("blue2"))
let ball = Sphere(radius=39pt, samples=28, smooth=true, fill=Color("orange2"))
let ring = Torus(radius=62pt, tube_radius=12pt, samples=28, smooth=false, fill=Color("green3"))
let center = [72pt, 0pt, 0pt]
mut spin = 0deg
mut heading = -75deg
sig camera = Camera3D(azimuth=heading, elevation=22deg, zoom=0.82, perspective=true)
<Scene3D camera={camera}>
    {Transform3D(block, translation=[-101pt, 0pt, 0pt], rotation=[0deg, spin, spin])}
    {Transform3D(ball, translation=center)}
    {Transform3D(ring, translation=center, rotation=[68deg + spin, 0deg, 0deg])}
</Scene3D>
<Animation flow="parallel">
    {animate(spin, to=360deg, duration=6s, ease="linear")}
    <Animation flow="sequence">
        {animate(heading, to=-105deg, duration=3s, ease="smootherstep")}
        {animate(heading, to=-75deg, duration=3s, ease="smootherstep")}
    </Animation>
</Animation>
```

`Transform3D` पहले समान स्केल, फिर x/y/z रोटेशन, और अंत में ट्रांसलेशन लागू करता है।
किसी भी ट्रांसफ़ॉर्म इनपुट के लिए सिग्नल का उपयोग करें। कैमरा `azimuth`, `elevation`,
`roll`, `target`, `zoom`, और `focal_distance` स्वीकार करता है। पर्सपेक्टिव प्रोजेक्शन के
लिए `perspective` सक्षम करें।

## ज्योमेट्री

| उपयोग करें | क्या बनाने के लिए |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | बॉक्स के आकार के सॉलिड्स। |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | विन्यास योग्य त्रिज्या और सैंपलिंग रिज़ॉल्यूशन वाले गोल सॉलिड्स। |
| `Line3D(start, end)`, `Dot3D(point)` | किसी वर्ल्ड पॉइंट पर एक बेलनाकार सेगमेंट या गोलाकार मार्कर। |
| `Arrow3D(start, end)` | स्क्रीन की ओर मुँह किए हुए शीर्ष वाला डेप्थ-टेस्टेड तीर। |
| `Mesh3D(points, triangles)` | शून्य-आधारित त्रिभुज इंडेक्स वाला मेश। प्रत्येक बिंदु लंबाई में `[x, y, z]` होता है। |
| `SurfaceGrid(points, columns)` | निश्चित स्तंभ संख्या के साथ बिंदुओं की पंक्तियों से बनी सतह। |
| `Path3D`, `Scatter3D`, `Wireframe` | स्क्रीन-चौड़ाई वाले पाथ, मार्कर और मेश के किनारे। |

सॉलिड्स और इंडेक्स्ड मेश डिफ़ॉल्ट रूप से शेडेड होते हैं। सतह पर लाइटिंग को इंटरपोलेट करने
के लिए `Sphere`, `Torus`, या `Dot3D` पर `smooth=true` का उपयोग करें। एक `Mesh3D` प्रत्येक
वर्टेक्स के लिए `normals` में एक दिशा प्रदान कर सकता है। डेमो में एक फ़्लैट-शेडेड टोरस के
छेद में एक स्मूद-शेडेड गोला केंद्रित है। क्यूब भी फ़्लैट-शेडेड है। निर्दिष्ट फ़िल रंग को
यथावत रखने के लिए `lit=false` पास करें। पारभासी (ट्रांसल्यूसेंट) प्रभाव के लिए अल्फ़ा वाले
रंग का उपयोग करें। WebGPU प्रति सैंपल अपारदर्शी दृश्यता को हल करता है और भारित (वेटेड)
ब्लेंडिंग का उपयोग करके पारभासी ज्योमेट्री को कंपोज़िट करता है।

## सीन में प्लॉट और एनोटेशन रखें

`ThreeDAxes.frame()`, `ax.plot_surface(f)`, और `ax.plot_parametric_curve(f)` उसी
`Scene3D` के लिए ऑब्जेक्ट बनाते हैं। डेटा निर्देशांकों पर सॉलिड्स रखने के लिए
`ax.c2p([x, y, z])` का उपयोग करें। कैमरा ट्रांज़िशन, सतहों, स्ट्रीमलाइंस और वेक्टर फ़ील्ड
के लिए [3D प्लॉट्स](charts/3d-plots.md) देखें।

किसी सीधे लेबल को सीन के एक बिंदु का अनुसरण कराने के लिए उसकी 2D स्थिति हेतु
`project3d(point, camera, depth=depth)` का उपयोग करें। लेबल की स्थिति को कैमरे से
स्वतंत्र रखने के लिए उसे सीधे कैनवास में रखें।

## मेश शेडर

ऐसे `Mesh3D` पर `opaque = true` सेट करें जिसका फ़्रैगमेंट शेडर या फ़िल हमेशा पूरी तरह
अपारदर्शी रंग आउटपुट करता है, ताकि WebGPU उसका ट्रांसपेरेंसी पास छोड़ सके।

```ebi-demo-open
fn stretch(ctx: VertexContext): List<Length, 3> {
    let p = ctx.position
    return [p[0], p[1], p[2] * 1.4]
}

fn shade(ctx: FragmentContext): Color {
    let light = 0.25 + 0.75 * max(0, ctx.normal[0] * 0.6 + ctx.normal[2] * 0.8)
    return Rgb(0.3 * light, 0.7 * light, light)
}

let ball = Sphere(radius=54pt, smooth=true)
<Scene3D>
    {Mesh3D(ball.points, ball.triangles, normals=ball.normals, vertex=stretch, fragment=shade)}
</Scene3D>
```

### एनिमेटेड महासागर

GPU क्रमशः 289, 145, और 73 वर्टेक्स चौड़े तीन मेश स्तर उत्पन्न करता है। त्रिभुज पड़ोसी
स्तरों को उनके साझा किनारों पर जोड़ते हैं। जैसे-जैसे तरंगों की तरंगदैर्ध्य स्थानीय मेश या
पिक्सेल अंतराल के करीब पहुँचती है, वेव बैंड धीरे-धीरे फ़ेड हो जाते हैं। एक धीमी लंबी लहर
(स्वेल) के ऊपर दो अधिक मजबूत मध्यम-स्तरीय बैंड और ज्योमेट्रिक चॉप की एक बारीक परत होती है।
लंबी स्वेल और प्राथमिक तरंगें उन्नत पर्लिन नॉइज़ (Perlin noise) का उपयोग करती हैं, जबकि
द्वितीयक तरंगों और चॉप के लिए सिम्प्लेक्स नॉइज़ का उपयोग होता है। एक सिम्प्लेक्स वॉर्प
तरंगों के शिखरों के अंतराल और दिशा में विविधता लाता है। वर्टेक्स शेडर मेश को विस्थापित
करता है और पीछे से प्रकाशित शिखरों के लिए सबसरफेस स्कैटरिंग की गणना करता है। फ़्रैगमेंट
शेडर सतह के नॉर्मल के लिए उसी वेव फ़ील्ड का उपयोग करता है, ऊँचे शिखरों पर टूटे हुए
व्हाइटकैप्स (झाग) जोड़ता है, और सिम्प्लेक्स रिपल्स के आठ ऑक्टेव को फ़िल्टर करने के लिए
`FragmentContext.pixel_size` का उपयोग करता है। आकाश और फ़्रेसनेल (Fresnel) परावर्तन उसी
रिमोट रूप से लोड किए गए HDR पैनोरमा से सैंपल लेते हैं।

```ebi-scene
../scenes/mesh_shaders.ebi
```

[सीन सोर्स](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Blender नॉइज़ ऑक्टेव्स](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
