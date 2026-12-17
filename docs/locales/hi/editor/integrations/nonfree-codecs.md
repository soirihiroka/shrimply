# नॉन-फ़्री कोडेक

Linux, macOS और Windows के डेस्कटॉप बिल्ड मुख्य एडिटर बाइनरी में मालिकाना वेंडर
SDK को शामिल किए बिना एक अलग वर्कर प्रोसेस के माध्यम से स्थानीय RED R3D (`.r3d`)
और Blackmagic RAW (`.braw`) फ़ुटेज को डिकोड कर सकते हैं।

## फ़ॉर्मैट के अनुसार सेटअप

| फ़ॉर्मैट | उपलब्धता | सेटअप |
| --- | --- | --- |
| RED R3D (`.r3d`) | Linux x86-64 Flatpak, Apple Silicon macOS ऐप, Windows x86-64 बिल्ड | **सेटिंग्स → इंटीग्रेशन → नॉन-फ़्री कोडेक** खोलें, वेंडर लाइसेंस अनुबंध की समीक्षा करें, एडाप्टर और रनटाइम लाइब्रेरी डाउनलोड करें, और नई क्लिप के लिए डिकोडिंग चालू करें। |
| Blackmagic RAW (`.braw`) और कस्टम बिल्ड | स्रोत बिल्ड | वेंडर SDK के साथ वर्कर और वेंडर एडाप्टर बिल्ड करें, फिर `SHRIMPLY_BRAW_WORKER` या `SHRIMPLY_RED_WORKER` को वर्कर निष्पादन योग्य फ़ाइल पर इंगित करें। SDK संस्करण और बिल्ड फ़्लैग के लिए [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) देखें। |

वेंडर SDK और रनटाइम लाइसेंस शर्तों के लिए
[लाइसेंस](../../licenses.md#nonfree-sdk-and-codec-terms) देखें।
