# गणित

`Tex` [KaTeX सिंटैक्स](https://katex.org/docs/supported) के साथ [RaTeX](https://github.com/erweixin/RaTeX) का उपयोग करके [Box](../layout.md) के भीतर गणितीय संकेतन टाइपसेट करता है।

```ebi-demo-open
let equation = <Tex font_size={24pt} x_align={Align.Center} y_align={Align.Center}>
    \mathbf{A} = \begin{pmatrix} x^2 & \alpha \\ \beta & \frac{1}{2} \end{pmatrix}
</Tex>
equation.write(duration=750ms)
equation.select(part=r"\\alpha", color=Color("blue2"), duration=350ms)
wait(350ms)
equation.edit(r"\\sqrt{y_1}", part=r"\\alpha", duration=900ms)
wait(650ms)
```

## टाइपसेटिंग और फ़ॉन्ट

- बहु-पंक्ति LaTeX सीधे `<Tex>...</Tex>` के XML बॉडी में लिखें। स्ट्रिंग एक्सप्रेशन पास करते समय रॉ स्ट्रिंग (`r"..."`) का उपयोग करें ताकि कर्ली ब्रेसेस यथावत रहें, और `Tex(r"\\sum_{i=1}^n i")` की तरह प्रत्येक LaTeX बैकस्लैश को दोगुना लिखें।
- `Tex` डिफ़ॉल्ट रूप से डिस्प्ले स्टाइल (`display=true`) उपयोग करता है। इनलाइन गणित को `$...$` / `\(...\)` में लपेटें या `display=false` पास करें।
- `font_size` सूत्र का आकार बदलता है, `color` गणित की स्याही का रंग सेट करता है, और `fill`, `padding` व संरेखण बाहरी `Box` को कॉन्फ़िगर करते हैं।
- अनस्टाइल्ड ग्लिफ़्स के लिए `font` को `"math"` (डिफ़ॉल्ट), `"serif"`, `"sans-serif"` या `"monospace"`, और `font_weight` को `400` (रेगुलर) या `700` (बोल्ड) पर सेट करें। `\mathcal{F}` और `\mathbb{R}` जैसे स्पष्ट LaTeX कमांड हमेशा अपने समर्पित सिंबल फ़ॉन्ट का उपयोग करते हैं।

## अंश चुनना और संपादित करना

- किसी पूर्ण उप-व्यंजक (जैसे `x^2`, `\alpha` या `\frac{1}{2}`) को रंगने के लिए `equation.select(part=r"\\alpha", color=Color("blue2"))` कॉल करें और हाइलाइट हटाने के लिए `equation.select()` कॉल करें। स्रोत क्रम में दूसरे मिलान को लक्षित करने के लिए `occurrence=2` पास करें।
- पूरे व्यंजक को बदलने के लिए `equation.edit(new_formula)` कॉल करें, या किसी एक अंश को बदलने के लिए `part=...` (और वैकल्पिक रूप से `occurrence=...`) जोड़ें। अपरिवर्तित अंश सहजता से अपने नए स्थानों पर खिसकते हैं, डिलिमिटर लगातार आकार बदलते हैं, हटाए गए अंश के फ़ेड आउट होने के बाद नया अंश फ़ेड इन होता है, और कोई भी सक्रिय चयन स्वतः हट जाता है।

## संपादनों के बीच पदों का मिलान

पुराने और नए सूत्रों के बीच पदों की संगति निर्दिष्ट करने के लिए `equation.edit(...)` को `matches=[{from=..., to=...}]` पास करें। एक साधारण स्ट्रिंग पहली उपस्थिति चुनती है; `{part="x", occurrence=2}` एक विशिष्ट उपस्थिति चुनता है। दोनों ओर मिलान किए गए अंश दृश्यमान, पूर्ण और परस्पर असंयुक्त होने चाहिए:

```ebi-scene
../scenes/tex_matching.ebi
```
