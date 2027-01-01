# macOS

## आवश्यकताएँ

- **OS:** macOS 15 या उसके बाद का संस्करण।
- **हार्डवेयर:** Metal और VideoToolbox के साथ Apple Silicon या Intel Mac।

## Intel Mac पर इंस्टॉल करें

[Releases](https://github.com/soirihiroka/shrimply/releases) से अपने चैनल के लिए `macos-x86_64.zip` आर्काइव डाउनलोड करें, इसे अनज़िप करें और ऐप को Applications में ले जाएँ। ये बिल्ड ad-hoc साइनिंग का उपयोग करते हैं। वैकल्पिक RED और Blackmagic RAW डाउनलोड केवल macOS पर Apple Silicon के लिए उपलब्ध हैं।

## Homebrew से इंस्टॉल करें (Apple Silicon)

Shrimply Tumbleweed (`main` से रोलिंग बिल्ड) इंस्टॉल करें:

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Tumbleweed के साथ `Shrimply Dev.app` के रूप में Shrimply Dev (`dev` से सक्रिय विकास बिल्ड) इंस्टॉल करने के लिए:

```console
$ brew install --cask soirihiroka/tap/shrimply-dev
```

नवीनतम बिल्ड पर अपडेट करने के लिए:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
$ brew upgrade --cask soirihiroka/tap/shrimply-dev
```

## प्लेटफ़ॉर्म नोट्स

- दोनों cask इंस्टॉल और अपग्रेड पर macOS क्वारंटाइन एट्रिब्यूट को स्वचालित रूप से हटा देते हैं (Shrimply ad-hoc साइन किया गया है)।
- macOS पर Shrimply डिफ़ॉल्ट रूप से Liquid Glass विंडो शैली का उपयोग करता है; **सेटिंग्स → स्वरूप** में शैलियाँ बदलें।
