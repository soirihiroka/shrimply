# चार्ट्स

`Axes()` या `NumberPlane()` के साथ निर्देशांक प्रणाली बनाएं, और फिर कर्व, स्कैटर
प्लॉट, डिस्ट्रीब्यूशन, हीटमैप या 3D सतहों को Ebi एलिमेंट्स के रूप में माउंट करें।

```ebi-demo-open
let ax = NumberPlane(x_range=[-6, 6, 2], y_range=[-2, 2, 1])
let amplitude = reflect(1)
fn wave(x: Number, phase: Number): Number {
    return amplitude * sin(x + phase)
}
mut phase = 0
<Plot axes={ax}>
    {ax.plot(wave, parameter=phase, fill=Color("blue2"))}
    {ax.scatter([[0, wave(0, phase)]], radius=4pt, fill=Color("orange3"))}
</Plot>
animate(phase, to=TAU, duration=3s, ease="linear")
```

`[min, max, step]` रेंज में, `step` अक्षों पर टिक स्पेसिंग और प्लॉट किए गए फ़ंक्शन
के लिए सैंपलिंग स्पेसिंग तय करता है। `x_length` और `y_length` में `320pt` जैसी लंबाई
दी जाती है।

## साझा स्केल, श्रेणियाँ और तिथियाँ

विभिन्न पैनलों में `LinearScale`, `CategoryScale` या `DateTimeScale` इंस्टेंस साझा
करें ताकि मान एक सीध में रहें — इसके लिए `Grid(spans=...)` और एक साझा `Axis` का
उपयोग करें:

```ebi-scene
scenes/scales.ebi
```

- `scale_input(scale, text)` श्रेणी या टाइमस्टैम्प स्ट्रिंग को संख्यात्मक डेटा
  निर्देशांकों में बदलता है; `scale_value(scale, value)` डेटा मानों को बिंदु
  स्थितियों पर मैप करता है।
- `CategoryScale(domain=["North", "South"], range=[-72pt, 72pt])` श्रेणियों को `0`
  से शुरू होने वाले बराबर बैंड के केंद्र में रखता है।
- `DateTimeScale` `YYYY-MM-DD` तिथियाँ या UTC में RFC 3339 टाइमस्टैम्प स्वीकार करता
  है; `Axis` पर टिक को `format="%Y-%m-%d"` या `"%H:%M:%S%.3f"` से फ़ॉर्मेट करें।

## हीटमैप और कॉन्टूर

`Heatmap`, `ContourPlot`, `Histogram2D` और `Hexbin` 2D डेटा को `ColorScale`
(`palette`: `"viridis"`, `"plasma"`, `"inferno"`, `"magma"`, `"turbo"`,
`"coolwarm"` या `"gray"`; `normalization`: `"linear"` या `"log"`) और वैकल्पिक
`ColorBar` के माध्यम से मैप करते हैं (`color_value(scale, value)` सीधे रंग का
सैंपल लेता है):

```ebi-scene
scenes/heatmap.ebi
```

| चार्ट | इनपुट डेटा |
| --- | --- |
| `Heatmap` | संख्यात्मक पंक्तियों की आयताकार मैट्रिक्स (प्रति सेल एक मान)। |
| `ContourPlot` | आरोही `levels` के साथ 2×2 या उससे बड़ा सैंपल ग्रिड (`filled=true` बैंड में रंग भरता है)। |
| `Histogram2D` | `bins=[columns, rows]` में बांटे गए `{x, y}` रिकॉर्ड। |
| `Hexbin` | दो ऑफ़सेट षट्भुज ग्रिड पर बांटे गए `{x, y}` रिकॉर्ड। |

## चार्ट गाइड्स

- <span id="plot-functions-data-and-annotations"></span>[फ़ंक्शन और डेटा](charts/functions-and-data.md): 2D अक्ष, कर्व, विकृत होने वाले ग्रिड, मल्टी-ट्रेस प्लॉट और लाइव सिग्नल।
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[डिस्ट्रीब्यूशन और सीरीज़](charts/distributions.md): हिस्टोग्राम, डेंसिटी अनुमान, बॉक्स/वायलिन प्लॉट और मल्टी-सीरीज़ चार्ट।
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[3D प्लॉट्स और फ़ील्ड्स](charts/3d-plots.md): `ThreeDAxes`, सतहें, स्ट्रीमलाइंस और वेक्टर फ़ील्ड।
