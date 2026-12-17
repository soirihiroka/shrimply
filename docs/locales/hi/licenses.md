# लाइसेंस

Shrimply एक मुफ़्त सॉफ़्टवेयर है जिसे GNU General Public License,
वर्ज़न 3 या बाद के संस्करण के तहत लाइसेंस प्राप्त है। [कंप्यूट सर्वर](servers/compute-server.md) को अलग से
GNU Affero General Public License, वर्ज़न 3 या बाद के संस्करण के तहत लाइसेंस प्राप्त है।

वैकल्पिक GPU बैकएंड, कोडेक और डाउनलोड किए गए मॉडल वेट्स की अपनी स्वयं की
लाइसेंस शर्तें होती हैं, जो उन तृतीय-पक्ष घटकों पर लागू होती हैं और Shrimply के
GPL या AGPL लाइसेंस द्वारा प्रतिस्थापित नहीं होतीं।

## नॉन-फ़्री SDK और कोडेक शर्तें

| घटक | शर्तें |
| --- | --- |
| NVIDIA GPU इंटरफ़ेस | GPU-त्वरित सुविधाएँ NVIDIA के [CUDA Toolkit और डिस्प्ले ड्राइवर](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) और [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) का उपयोग करती हैं। इन सुविधाओं को बिल्ड करने या उपयोग करने से पहले NVIDIA की शर्तों की समीक्षा करें। |
| RED R3D और Blackmagic RAW | कोडेक वर्कर और IPC क्रेट MIT लाइसेंस के तहत हैं। प्रत्येक वेंडर SDK और पुनर्वितरण योग्य रनटाइम की अपनी शर्तें लागू रहती हैं: [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) और [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2)। सेटअप के लिए [नॉन-फ़्री कोडेक](editor/integrations/nonfree-codecs.md) देखें। |
| FDK AAC | वैकल्पिक FDK AAC बिल्ड में [FDK AAC लाइसेंस](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE) के तहत अलग सूचना, सोर्स-उपलब्धता और पेटेंट आवश्यकताएँ लागू होती हैं। मानक Shrimply निर्यात इसके बजाय मुफ़्त Shrimply AAC लाइब्रेरी से लिंक होते हैं। |

## कंप्यूट सर्वर और मॉडल वेट्स

कंप्यूट सर्वर स्वयं GNU Affero General Public License, वर्ज़न 3 या बाद के
संस्करण के तहत लाइसेंस प्राप्त है
([compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE))।
डाउनलोड किए गए तृतीय-पक्ष मॉडल वेट्स अपने स्वयं के लाइसेंस समझौतों के अधीन रहते हैं:

<a id="minimax-h3-license"></a>

### MiniMax H3

MiniMax H3 वीडियो जनरेशन वेट्स **MiniMax H3 Community License Agreement** द्वारा
नियंत्रित होते हैं। इसका उपयोग इसके लागू क्षेत्र (Applicable Territory, जिसमें
यूरोपीय संघ, यूनाइटेड किंगडम, दक्षिण कोरिया और संयुक्त राज्य अमेरिका शामिल नहीं
हैं) तक सीमित है, साथ ही उपयोग, वितरण और व्यावसायिक उपयोग पर अतिरिक्त प्रतिबंध
लागू हैं। मॉडल डाउनलोड करने से पहले
[अपस्ट्रीम MiniMax H3 लाइसेंस](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)
पढ़ें।

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 और 2.5 **bilibili Model Use License Agreement** द्वारा नियंत्रित होते हैं।
मॉडल डाउनलोड करने से पहले समझौता पढ़ें:

- [अपस्ट्रीम IndexTTS लाइसेंस](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Shrimply में शामिल प्रति](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

VGGT_SPARK और VGGT-1B मॉडल वेट्स **Creative Commons Attribution-NonCommercial
4.0 International (CC BY-NC 4.0)** के तहत लाइसेंस प्राप्त हैं।

### अन्य मॉडल और सूचनाएँ

अतिरिक्त मॉडल वेट्स और निर्भरताएँ—जिनमें SAM 2.1 (Apache 2.0),
PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause),
SALAD (GPLv3), और Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)) शामिल हैं—
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md)
में सूचीबद्ध हैं।

## Ebi में बंडल की गई कलाकृति और फ़ॉन्ट

Ebi ओपन-सोर्स लाइसेंस के तहत तृतीय-पक्ष आइकन कैटलॉग और गणित फ़ॉन्ट बंडल करता है;
Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX और KaTeX फ़ॉन्ट
सूचनाओं के लिंक के लिए [Ebi विकास](ebi/development.md#bundled-artwork-and-fonts)
देखें, और संपूर्ण शर्तों के लिए रिपॉज़िटरी का
[मुख्य लाइसेंस](https://github.com/soirihiroka/shrimply/blob/main/LICENSE) और
[तृतीय-पक्ष सूचनाएँ](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
देखें।
