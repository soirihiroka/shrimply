# लाइसेंस

Shrimply एक मुफ़्त सॉफ़्टवेयर है जिसे GNU General Public License,
वर्ज़न 3 या बाद के संस्करण के तहत लाइसेंस प्राप्त है। कंप्यूट सर्वर को अलग से
GNU Affero General Public License, वर्ज़न 3 या बाद के संस्करण के तहत लाइसेंस प्राप्त है।

कुछ वैकल्पिक सुविधाएँ और GPU बैकएंड वेंडर SDK, रनटाइम या मॉडल वेट्स पर निर्भर करते हैं,
जिनकी अपनी अलग लाइसेंस शर्तें होती हैं। वे शर्तें तृतीय-पक्ष घटकों पर लागू होती हैं
और Shrimply के GPL या AGPL लाइसेंस द्वारा प्रतिस्थापित नहीं होतीं।

## नॉन-फ़्री SDK और कोडेक शर्तें

| घटक | शर्तें |
| --- | --- |
| NVIDIA GPU इंटरफ़ेस | GPU-त्वरित सुविधाएँ NVIDIA के [CUDA Toolkit और डिस्प्ले ड्राइवर](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) और [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) का उपयोग करती हैं। इन सुविधाओं को बिल्ड करने या उपयोग करने से पहले NVIDIA की शर्तों की समीक्षा करें। |
| RED R3D और Blackmagic RAW | कोडेक वर्कर और IPC क्रेट MIT लाइसेंस के तहत हैं। प्रत्येक वेंडर SDK और पुनर्वितरण योग्य रनटाइम की अपनी शर्तें लागू रहती हैं: [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) और [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2)। सेटअप के लिए [नॉन-फ़्री कोडेक](editor/integrations/nonfree-codecs.md) देखें। |
| FDK AAC | वैकल्पिक FDK AAC बिल्ड में [FDK AAC लाइसेंस](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE) के तहत अलग सूचना, सोर्स-उपलब्धता और पेटेंट आवश्यकताएँ लागू होती हैं। मानक Shrimply निर्यात इसके बजाय मुफ़्त Shrimply AAC लाइब्रेरी से लिंक होते हैं। |

## अन्य घटकों के लाइसेंस

- **कंप्यूट सर्वर:** [कंप्यूट सर्वर लाइसेंस](compute-server/licenses.md)
  में AGPLv3, MiniMax H3, IndexTTS, VGGT-1B और अन्य डाउनलोड किए गए मॉडल
  वेट्स शामिल हैं।
- **Ebi:** [बंडल की गई कलाकृति और फ़ॉन्ट](ebi/development.md#bundled-artwork-and-fonts)
  में Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX और
  KaTeX गणित फ़ॉन्ट शामिल हैं।

संपूर्ण शर्तों के लिए रिपॉज़िटरी का
[मुख्य लाइसेंस](https://github.com/soirihiroka/shrimply/blob/main/LICENSE),
[कंप्यूट सर्वर लाइसेंस](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE),
और [तृतीय-पक्ष सूचनाएँ](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
देखें।
