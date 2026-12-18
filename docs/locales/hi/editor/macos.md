# macOS

## आवश्यकताएँ

- **OS:** macOS 15 या बाद का संस्करण।
- **हार्डवेयर:** Apple Silicon या Intel Mac।

## Intel Mac पर इंस्टॉल करें

[रिलीज़](https://github.com/soirihiroka/shrimply/releases) से `macos-x86_64.zip` डाउनलोड करें, ज़िप खोलें और ऐप को Applications फ़ोल्डर में ले जाएँ।

## Homebrew से इंस्टॉल करें (Apple Silicon)

Shrimply कास्क इंस्टॉल करें:

```console
$ brew install --cask soirihiroka/tap/shrimply
```

नवीनतम बिल्ड पर अपडेट करने के लिए:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
```

## प्लेटफ़ॉर्म नोट्स

- कास्क इंस्टॉल और अपग्रेड के दौरान macOS क्वारंटाइन एट्रिब्यूट्स को स्वतः हटा
  देता है (Shrimply एड-हॉक साइन्ड है)।
- macOS पर Shrimply डिफ़ॉल्ट रूप से Liquid Glass विंडो स्टाइल का उपयोग करता है;
  **सेटिंग्स → रूप-रंग** में स्टाइल बदलें।
