# Linux

## आवश्यकताएँ

* x86_64 Linux (Fedora 44 या समकक्ष)।
* **GPU**: Vulkan 1.3 ड्राइवर। हार्डवेयर वीडियो डीकोड/एन्कोड NVIDIA पर NVDEC/NVENC और AMD (Mesa RADV/RadeonSI) तथा Intel पर VA-API का उपयोग करता है।
* **ऑडियो**: **PipeWire** या **PulseAudio** (केवल ALSA समर्थित नहीं है)।

## इंस्टॉल करें

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-nori.flatpakref
```

मैनुअल Flatpak बंडल (`shrimply-nori-x86_64.flatpak`) [GitHub Releases](https://github.com/soirihiroka/shrimply/releases) पर भी उपलब्ध हैं।

## GPU चयन

स्वचालित चयन पहले NVDEC, फिर VA-API, और उसके बाद सॉफ़्टवेयर वीडियो डीकोडिंग का प्रयास करता है। किसी विशिष्ट Vulkan अडैप्टर को चुनने के लिए, **सेटिंग्स → प्रदर्शन → एक्सेलरेशन डिवाइस** सेट करें और रीस्टार्ट करें, या `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128` सेट करें। हार्डवेयर वीडियो बैकएंड अनिवार्य करने के लिए, `SHRIMPLY_GPU=nvdec` या `SHRIMPLY_GPU=vaapi` सेट करें।

Intel Xe और नए GPU पर 3D रे-ट्रेसिंग डी-नॉइज़िंग के लिए, Open Image Denoise हेतु Intel का Level Zero GPU ड्राइवर इंस्टॉल करें।
