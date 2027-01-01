# Linux

## आवश्यकताएँ

- **OS:** x86-64 Linux (Fedora 44 या समकक्ष)।
- **GPU:** Vulkan 1.3 ड्राइवर, NVIDIA पर NVDEC/NVENC या AMD (Mesa RADV/RadeonSI) और Intel पर VA-API का उपयोग करते हुए।
- **ऑडियो:** PipeWire या PulseAudio (केवल ALSA समर्थित नहीं है)।
- **पैकेज मैनेजर:** [Flatpak](https://flatpak.org)।

## Flatpak से इंस्टॉल करें

अपने उपयोगकर्ता खाते के लिए Shrimply Tumbleweed (`main` से रोलिंग बिल्ड) इंस्टॉल करें:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-tumbleweed.flatpakref
```

Tumbleweed के साथ Shrimply Dev (`dev` से सक्रिय विकास बिल्ड) इंस्टॉल करने के लिए:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-dev.flatpakref
```

नवीनतम बिल्ड पर अपडेट करने के लिए:

```console
$ flatpak update dev.shrimply.Shrimply dev.shrimply.Shrimply.Dev
```

### मैनुअल बंडल

स्टैंडअलोन `shrimply-x86_64.flatpak` (Tumbleweed) और `shrimply-dev-x86_64.flatpak` (Dev) बंडल [GitHub Releases](https://github.com/soirihiroka/shrimply/releases) पर भी उपलब्ध हैं।

## GPU चयन

Shrimply स्वचालित रूप से पहले NVDEC, फिर VA-API, और उसके बाद सॉफ़्टवेयर वीडियो
डीकोडिंग का प्रयास करता है। किसी विशिष्ट Vulkan अडैप्टर को चुनने के लिए,
**सेटिंग्स → प्रदर्शन → एक्सेलेरेशन डिवाइस** बदलें और रीस्टार्ट करें, या
`SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128` सेट करें। हार्डवेयर डीकोडिंग
अनिवार्य करने के लिए `SHRIMPLY_GPU=nvdec` या `SHRIMPLY_GPU=vaapi` सेट करें।

Intel Xe और नए GPU पर 3D रे-ट्रेसिंग डी-नॉइज़िंग के लिए, Open Image Denoise हेतु
Intel का Level Zero GPU ड्राइवर इंस्टॉल करें।
