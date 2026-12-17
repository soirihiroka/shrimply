# 2D और 3D सीन

`Scene2D` और `Scene3D` एक एनिमेट करने योग्य कैमरे के माध्यम से एलिमेंट्स या 3D ऑब्जेक्ट्स को फ़्रेम करते हैं, और मेल खाने वाले प्रोजेक्शन हेल्पर प्रदान करते हैं ताकि सीधे 2D कॉलआउट वर्ल्ड-स्पेस बिंदुओं को ट्रैक कर सकें।

| आयाम | कंटेनर | कैमरा | वर्ल्ड ↔ स्क्रीन प्रोजेक्शन |
| --- | --- | --- | --- |
| **2D** | `Scene2D(camera=...)` | `Camera2D(target=[0pt, 0pt], zoom=1, rotation=0deg)` | `project2d(point, camera)` और `unproject2d(pos, camera)` |
| **3D** | `Scene3D(camera=..., depth=1)` (उपनाम `Plot3D`) | `Camera3D(azimuth, elevation, roll, target, zoom, perspective, focal_distance)` | `project3d(point, camera, depth=depth)` |

दोनों कंटेनर सामान्य `Element` हैं जिनका आकार आप तय कर सकते हैं, जिन्हें क्लिप (`overflow="hidden"`) कर सकते हैं और किसी [`Box`](../layout.md) के अंदर रख सकते हैं। स्थिर HUD ओवरले और सीधे लेबल को सीन कंटेनर के बाहर रखें ताकि कैमरे का रोटेशन और ज़ूम उनकी टाइपोग्राफी को विकृत न करें।

## 2D सीन और कैमरे

```ebi-scene
../scenes/camera.ebi
```

- `Camera2D(target=[x, y], zoom=1, rotation=0deg)` `Scene2D` व्यूपोर्ट के भीतर `target` को केंद्रित करता है। `zoom` धनात्मक रहना चाहिए; धनात्मक `rotation` कैमरे को दक्षिणावर्त घुमाता है (जिससे दृश्य सामग्री वामावर्त घूमती है)।
- `project2d(point, camera)` किसी 2D वर्ल्ड बिंदु को दृश्य केंद्र के सापेक्ष स्क्रीन कोऑर्डिनेट में मैप करता है (जैसे ऊपर *Finish* जैसे सीधे लेबल के लिए), और `unproject2d(position, camera)` वापस मैप करता है। दोनों रिएक्टिव `sig` मान स्वीकार करते हैं।
- `Scene2D` के अंदर या बाहर, जब एक 2D एलिमेंट को सीधे किसी अन्य एलिमेंट के लेआउट बाउंड का अनुसरण करना हो तो [`Attach(...)`](../layout.md#attachments-and-layout-queries) का उपयोग करें।

## 3D सीन और ज्योमेट्री

3D सॉलिड, मेश और [3D प्लॉट्स](../charts/3d-plots.md) को एक ही `Scene3D` के अंदर रखें ताकि वे एक लाइव कैमरा और WebGPU डेप्थ बफ़र साझा कर सकें:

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

`Transform3D(object, scale=..., rotation=[rx, ry, rz], translation=[x, y, z])` इसी क्रम में एकसमान स्केल, XYZ रोटेशन और ट्रांसलेशन लागू करता है; कोई भी इनपुट सिग्नल स्वीकार करता है।

### सॉलिड, प्रिमिटिव और मेश

| कंस्ट्रक्टर | ज्योमेट्री |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | बॉक्स के आकार के सॉलिड। |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | कॉन्फ़िगर करने योग्य `radius` और `samples` वाले वक्र सॉलिड (`Sphere`, `Torus` या `Dot3D` पर `smooth=true` सतह के नॉर्मल को इंटरपोलेट करता है)। |
| `Line3D(start, end)`, `Dot3D(point)`, `Arrow3D(start, end)` | बेलनाकार खंड, गोलाकार बिंदु मार्कर और स्क्रीन की ओर मुख वाले शीर्ष के साथ डेप्थ-टेस्टेड तीर। |
| `Mesh3D(points, triangles, normals=...)` | इंडेक्स्ड त्रिभुज मेश (लंबाई में `[x, y, z]` बिंदु, शून्य-आधारित इंडेक्स त्रिक, प्रति-वर्टेक्स वैकल्पिक `normals`, और वैकल्पिक [GPU मेश शेडर](../graphics/shaders.md#3d-mesh-shaders))। |
| `SurfaceGrid(points, columns)` | निश्चित कॉलम संख्या वाले रो-मेजर बिंदुओं से बनी लाइव-वर्टेक्स सतह। |
| `Path3D`, `Scatter3D`, `Wireframe` | स्क्रीन-चौड़ाई वाली 3D पॉलीलाइन, पॉइंट क्लाउड और मेश किनारे। |

सॉलिड और मेश डिफ़ॉल्ट रूप से प्रकाशित (lit) होते हैं; समतल बिना प्रकाश वाले रंग के लिए `lit=false` पास करें, या पारदर्शिता के लिए पारभासी `Color` का उपयोग करें।

### 3D प्लॉट, लेबल और शेडर को संयोजित करना

- `ThreeDAxes` ऑब्जेक्ट (`ax.frame()`, `ax.plot_surface(f)`, `ax.plot_parametric_curve(f)`) सीधे `Scene3D` के अंदर माउंट होते हैं, और `ax.c2p([x, y, z])` डेटा कोऑर्डिनेट को वर्ल्ड लंबाई में बदलता है; [3D प्लॉट्स और फ़ील्ड](../charts/3d-plots.md) देखें।
- किसी लेबल की `position` को `Scene3D` के बाहर `project3d(world_point, camera, depth=depth)` से बाइंड करें ताकि वह स्क्रीन पर सपाट रहते हुए 3D बिंदु को ट्रैक करे।
- [GPU शेडर](../graphics/shaders.md#3d-mesh-shaders) देखें।
