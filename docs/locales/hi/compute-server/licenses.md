# कंप्यूट सर्वर लाइसेंस

कंप्यूट सर्वर स्वयं GNU Affero General Public License, वर्ज़न 3 या बाद के
संस्करण के तहत लाइसेंस प्राप्त है।
[compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE) देखें।

GPU त्वरण NVIDIA के
[CUDA Toolkit और डिस्प्ले ड्राइवर](https://docs.nvidia.com/cuda/eula/) पर निर्भर करता है।
सर्वर आवश्यकता पड़ने पर तृतीय-पक्ष मॉडल वेट्स भी डाउनलोड करता है। उन वेट्स पर
उनकी अपनी लाइसेंस शर्तें लागू रहती हैं और वे सर्वर के AGPL लाइसेंस के अंतर्गत नहीं आते।

## प्रतिबंधित मॉडल लाइसेंस

<a id="minimax-h3-license"></a>

### MiniMax H3

MiniMax H3 वीडियो जनरेशन वेट्स **MiniMax H3 Community License Agreement** द्वारा
नियंत्रित होते हैं। इसका उपयोग इसके लागू क्षेत्र (Applicable Territory) तक सीमित है,
जिसमें यूरोपीय संघ, यूनाइटेड किंगडम, दक्षिण कोरिया और संयुक्त राज्य अमेरिका शामिल नहीं हैं,
साथ ही उपयोग, वितरण और व्यावसायिक उपयोग पर अतिरिक्त प्रतिबंध लागू हैं। मॉडल डाउनलोड करने से
पहले [अपस्ट्रीम MiniMax H3 लाइसेंस](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)
पढ़ें।

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 और 2.5 **bilibili Model Use License Agreement** द्वारा नियंत्रित होते हैं।
मॉडल डाउनलोड करने से पहले समझौता पढ़ें:

- [अपस्ट्रीम IndexTTS लाइसेंस](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Shrimply में शामिल प्रति](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

VGGT_SPARK और VGGT-1B मॉडल वेट्स **Creative Commons Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)** के तहत लाइसेंस प्राप्त हैं।

## अन्य बंडल किए गए मॉडल और सूचनाएँ

अतिरिक्त मॉडल वेट्स और निर्भरताएँ—जिनमें SAM 2.1 (Apache 2.0),
PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause),
SALAD (GPLv3), और Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)) शामिल हैं—
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md)
में सूचीबद्ध हैं।
