# Manim

Shrimply टाइमलाइन पर [3b1b Manim](https://github.com/3b1b/manim) सीन रख सकता है।
सीन पारदर्शी पृष्ठभूमि के साथ प्रोजेक्ट के कैनवास आकार और फ़्रेम रेट पर रेंडर होता
है।

Manim फ़ाइलों को चलाने से पहले स्वीकृति आवश्यक होती है। देखें
[स्रोत विश्वास](../integrations.md#source-trust)।

Manim दृश्य केवल स्थानीय डेस्कटॉप प्रोजेक्ट में काम करते हैं और साझा [Project Server](../../servers/project-server.md) प्रोजेक्ट या [वेब एडिटर](../web.md) के साथ संगत नहीं हैं। चूँकि Manim स्थानीय फ़ाइलों पर सीधे Python निष्पादित करता है और सहोदर मॉड्यूल या बाहरी संपत्तियाँ आयात कर सकता है, इसलिए Manim दृश्यों को साझा प्रोजेक्ट में जोड़ने से पहले मीडिया फ़ाइलों में रेंडर करें।

## सीन बनाएँ

Shrimply ManimGL के एक निश्चित संस्करण का उपयोग करता है। Windows और Flatpak पर,
पहली बार Manim सीन खोलने पर, Shrimply Manim एनवायरनमेंट डाउनलोड करता है और ऑफ़लाइन
उपयोग के लिए इसे कैश करता है। उपलब्ध होने पर Windows `UV` एनवायरनमेंट वेरिएबल या
आपके `PATH` से `uv` का उपयोग करता है। अन्यथा, Shrimply `uv.exe` डाउनलोड और
सत्यापित करता है तथा इसे `%LOCALAPPDATA%\Shrimply\uv` में रखता है।

सीन फ़ाइलें `manimlib` आयात करती हैं और कम से कम एक `Scene` सबक्लास परिभाषित करती
हैं।

```python
from manimlib import *


class HelloShrimply(Scene):
    def construct(self):
        square = Square()
        circle = Circle()
        circle.set_fill(BLUE, opacity=0.5)

        self.play(ShowCreation(square))
        self.wait()
        self.play(ReplacementTransform(square, circle))
        self.wait()
```

सीन के `play` और `wait` कॉल इसकी अवधि निर्धारित करते हैं। सीन लोड होने के बाद
Shrimply टाइमलाइन आइटम को उस अवधि में अपडेट करता है। बिना किसी `play` या `wait`
कॉल वाला सीन एक स्थिर फ़्रेम बन जाता है।

## सीन आयात और संपादित करें

**मीडिया इम्पोर्ट करें…** के साथ वीडियो ट्रैक पर `.py` फ़ाइल आयात करें, या इसे
टाइमलाइन पर खींचें। इंस्पेक्टर में इसके Manim नियंत्रण खोलने के लिए आइटम को चुनें।

यदि फ़ाइल एकाधिक सीन क्लास परिभाषित करती है, तो **सीन** नियंत्रण से एक चुनें।
सीन बदलने से पहले चुने गए सीन के पैरामीटर मान साफ़ हो जाते हैं। **एंटी-एलियासिंग**
किनारों को चिकना करता है और अधिक समय लेता है।

Python स्रोत संपादित करने के बाद, सीन को पुनः बिल्ड करने और इसकी सीन सूची तथा
पैरामीटर रीफ़्रेश करने के लिए Manim इंस्पेक्टर में रीलोड बटन पर क्लिक करें। Python
त्रुटियाँ उसी इंस्पेक्टर में दिखाई देती हैं।

## इंस्पेक्टर में पैरामीटर दिखाएँ

`shrimply_manim` Python मानों को इंस्पेक्टर नियंत्रणों में बदल देता है। प्रत्येक
कॉल Shrimply में सेट किया गया मान लौटाता है, या यदि सेट नहीं किया गया है तो
डिफ़ॉल्ट मान लौटाता है। सीन लोड करते समय Shrimply `shrimply_manim` प्रदान करता
है। यह अपस्ट्रीम Manim का हिस्सा नहीं है।

इन फ़ंक्शन को `construct` के भीतर कॉल करें ताकि प्रत्येक सीन केवल अपने स्वयं के
नियंत्रण दिखाए:

```python
from fractions import Fraction

from manimlib import *
from shrimply_manim import use_color, use_fraction, use_float, use_option


class ReflectedScene(Scene):
    def construct(self):
        radius = use_float(
            1.0,
            min=0.25,
            max=3.0,
            step=0.25,
            key="radius",
            label="Radius",
        )
        color = use_color("blue3", key="color", label="Color")
        entrance = use_option(
            ["Draw", "Fade"],
            key="entrance",
            label="Entrance",
        )
        hold = use_fraction(
            Fraction(1, 2),
            key="hold",
            label="Hold time",
        )

        circle = Circle(radius=radius)
        circle.set_fill(color, opacity=0.5)
        if entrance == "Draw":
            self.play(ShowCreation(circle))
        else:
            self.play(FadeIn(circle))
        self.wait(hold)
```

### उपलब्ध नियंत्रण

| फ़ंक्शन | इंस्पेक्टर नियंत्रण | उपयोगी विकल्प |
| --- | --- | --- |
| `use_int(default=0)` | पूर्णांक फ़ील्ड | `min`, `max`, और धनात्मक `step` |
| `use_float(default=0.0)` | दशमलव फ़ील्ड | `min`, `max`, और धनात्मक `step` |
| `use_fraction(default=Fraction(0))` | सटीक दशमलव फ़ील्ड | अवधि और ऐसे अन्य मानों के लिए उपयोग करें जिन्हें सटीक रहना चाहिए |
| `use_color(default="blue3")` | कलर पिकर | `#RRGGBB` मान या `blue1` से `blue5` तक का Adwaita रंग, और इसी तरह green, yellow, orange, red, purple, brown, light, और dark के लिए |
| `use_option(options, default=None)` | विकल्प मेनू | अद्वितीय स्ट्रिंग्स का एक गैर-रिक्त अनुक्रम; `default` न देने पर पहला विकल्प डिफ़ॉल्ट होता है |
| `use_bool(default=False)` | स्विच | `True` या `False` |
| `use_string(default="")` | एक-पंक्ति टेक्स्ट फ़ील्ड | कोई भी स्ट्रिंग |

प्रत्येक फ़ंक्शन केवल-कीवर्ड `key` और `label` तर्क भी स्वीकार करता है।
`label` वह नाम है जो इंस्पेक्टर में दिखाया जाता है। `key` वह स्थिर पहचान है जिसका
उपयोग प्रोजेक्ट में मान सहेजने के लिए किया जाता है।

### पैरामीटर दिशानिर्देश

* प्रत्येक पैरामीटर को एक स्पष्ट, अद्वितीय `key` दें। जनरेट की गई कुंजी कॉल क्रम का
  पालन करती है, इसलिए पैरामीटर जोड़ने या स्थानांतरित करने से सहेजा गया मान गलत
  नियंत्रण से जुड़ सकता है।
* कॉल को बिना शर्त और स्थिर क्रम में रखें, ताकि किसी अन्य पैरामीटर के बदलने पर
  इंस्पेक्टर स्थिर रहे।
* कुंजी के प्रकार को स्थिर मानें। यदि प्रकार बदलता है, तो एक नई कुंजी चुनें या
  इंस्पेक्टर में पैरामीटर रीसेट करें।
* मॉड्यूल स्कोप पर एक पैरामीटर, जिसमें सीन द्वारा आयातित सहोदर मॉड्यूल का पैरामीटर
  भी शामिल है, फ़ाइल के प्रत्येक सीन पर दिखाई देता है। सीन-विशिष्ट मान `construct`
  में होने चाहिए।
