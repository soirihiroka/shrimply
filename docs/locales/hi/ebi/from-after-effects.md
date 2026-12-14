# After Effects से माइग्रेशन

After Effects एक्सप्रेशन JavaScript या ExtendScript का उपयोग करते हैं। Shrimply एक्सप्रेशन [Ebi](syntax.md) का उपयोग करते हैं। नीचे दिए गए उदाहरण सामान्य पैटर्न का अनुवाद दिखाते हैं।

`value` एक्सप्रेशन से पहले की प्रॉपर्टी का मान है। `t` सटीक क्लिप समय है। जब किसी एक्सप्रेशन को एक सामान्य संख्या की आवश्यकता होती है, तो Ebi सेकंड में इसके मान का उपयोग करता है। उपलब्ध इनपुट और फ़ंक्शन के लिए [प्रॉपर्टी एक्सप्रेशन](expressions.md) देखें।

## निरंतर गति

यह प्रति सेकंड 40 डिग्री घुमाता है:

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
time * 40
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
t * 40
```

</figure>

</div>

## वेरिएबल

- `let` बाइंडिंग चलने पर एक स्नैपशॉट लेता है। इसका उपयोग उन मानों के लिए करें जिन्हें आप सहेजकर रखना चाहते हैं।
- `mut` एक ऐसा वेरिएबल बनाता है जिसे आप पुनः असाइन कर सकते हैं।
- `sig` एक Ebi सीन में लाइव फ़ॉर्मूला बनाता है। जब वह मान बदलता है जिस पर यह निर्भर करता है, तो सिग्नल नए मान का उपयोग करता है। प्रॉपर्टी एक्सप्रेशन पहले से ही प्रत्येक सैंपल पर चलते हैं, इसलिए उन एक्सप्रेशन में `let` और `mut` का उपयोग करें। देखें [बाइंडिंग और रिएक्टिविटी](variables.md#bindings-and-reactivity)।

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
speed = 40;
speed = 20;
time * speed
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
let initial_speed = 40
mut speed = initial_speed
speed = 20
t * speed
```

</figure>

</div>

## Wiggle और shake

`wiggle(frequency, amount)` वर्तमान मान के इर्द-गिर्द परिवर्तन करता है। सेकंड में समय को आवृत्ति (frequency) से गुणा करें। `shake` के परिणाम को मात्रा (amount) से स्केल करें और इसे वर्तमान मान में जोड़ें।

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
wiggle(5, 20)
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
value + shake(t * 5) * 20
```

</figure>

</div>

2D प्रॉपर्टी के लिए, प्रत्येक अक्ष को उसका अपना सीड दें:

```ebi
[
  x + shake(t * 5, 0) * 20,
  y + shake(t * 5, 1) * 20
]
```

## दोलन (Oscillation)

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
value + Math.sin(time * 4) * 20
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
value + sin(t * 4) * 20
```

</figure>

</div>

## मानों की रीमैपिंग

क्लैम्प किए गए प्रोग्रेस मान के साथ `lerp`, `linear` की जगह लेता है। यह दो सेकंड में 0 से 100 तक जाता है:

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
linear(time, 0, 2, 0, 100)
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
lerp(0, 100, clamp(t / 2s, 0, 1))
```

</figure>

</div>

## शर्तें

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
time < 1 ? 0 : 100
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
t < 1 ? 0 : 100
```

</figure>

</div>

## Shrimply में क्या उपलब्ध नहीं है

यहाँ `thisComp`, `thisLayer`, या किसी अन्य प्रॉपर्टी का लिंक नहीं है। एक्सप्रेशन कीफ़्रेम नहीं पढ़ सकते, इसलिए `loopIn()`, `loopOut()`, और `valueAtTime()` को कॉल करने के लिए कुछ नहीं होता।

रिपीट रणनीति का समर्थन करने वाली क्लिप को लूप करने के लिए, इंस्पेक्टर में **Options → Repeat** खोलें और **Strategy** को **Repeat** या **Ping Pong** पर सेट करें।
