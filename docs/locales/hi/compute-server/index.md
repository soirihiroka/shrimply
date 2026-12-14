# यह कैसे काम करता है

कंप्यूट सर्वर (`compute-server/src/main.py`) MessagePack पेलोड और स्ट्रीम किए गए इवेंट (`queued`, `progress`, `result`, `error`; प्रोटोकॉल 4.1) का उपयोग करके HTTP पर एडिटर प्रक्रिया से अलग ML और विज़न कार्यभार चलाता है।

## एंडपॉइंट

| एंडपॉइंट | उद्देश्य | डिवाइस |
| --- | --- | --- |
| `GET /` | सर्वर स्थिति, प्रोटोकॉल वर्ज़न, क्षमताएँ, Torch डिवाइस और लोड | — |
| `GET /tts/models`, `/pneuma/models`, `/video-generation/models` | उपलब्ध मॉडल कैटलॉग | — |
| `PUT /compute/device?device=<id>` | सक्रिय डिवाइस चुनें (`cpu`, `cuda:0`, …) | — |
| `PUT /compute/jobs/{job_id}/heartbeat`, `DELETE /compute/jobs/{job_id}` | जॉब कीपअलाइव और रद्दीकरण (`Shrimply-Job-ID` UUID हेडर से मिलान) | — |
| `POST /transcriptions` | स्पीच-टू-टेक्स्ट (Parakeet, Qwen3 ASR, Whisper, Distil-Whisper); 16 kHz सेगमेंट इंडेक्स | CUDA या CPU |
| `POST /speech` | टेक्स्ट-टू-स्पीच (Qwen3 TTS, IndexTTS 2 / 2.5); WAV लौटाता है | CUDA या CPU |
| `POST /pneuma/conversions` | वॉइस रूपांतरण (Pneuma, लोकल `.safetensors`/`.pth` वेट्स); WAV लौटाता है | CUDA या CPU |
| `POST /ocr` | एक PNG से प्रीव्यू टेक्स्ट पहचान (`PP-OCRv6-small`) | CUDA या CPU |
| `POST /sam2/analyses` | फ़्रेम आर्काइव से वीडियो सेगमेंटेशन (SAM 2.1) | CUDA या CPU |
| `POST /3dtracking/analyses` | फ़्रेम आर्काइव से 3D कैमरा ट्रैकिंग (COLMAP, VGGT-SLAM) | COLMAP: CUDA/CPU; VGGT-SLAM: CUDA |
| `POST /video-generations` | वीडियो जनरेशन (MiniMax H3, Wan 2.1 / 2.2) | केवल CUDA |

## मीडिया प्रारूप और सीमाएँ

ऑडियो एंडपॉइंट एन्कोडेड ऑडियो (`{kind: "encoded", data: <bytes>}`, जिसे PyAV/FFmpeg द्वारा डीकोड किया जाता है) या इंटरलीव्ड लिटिल-एंडियन float32 PCM (`{kind: "pcm", data: <bytes>, sample_rate, channels}`) स्वीकार करते हैं। इमेज के लिए Pillow रास्टर डीकोडर का उपयोग होता है (EXIF-ट्रांसपोज़ करके RGB में परिवर्तित; EPS, PDF, PSD और WMF अस्वीकार कर दिए जाते हैं)।

- **ऑडियो:** 512 MiB डीकोड सीमा; ट्रांसक्रिप्शन के लिए 512 MiB अपलोड सीमा; TTS (अधिकतम 15 s संदर्भ) और वॉइस रूपांतरण के लिए 64 MiB अपलोड सीमा।
- **OCR:** 64 MiB और 35,389,440 पिक्सेल तक का PNG।
- **वीडियो जनरेशन:** प्रति संदर्भ आइटम 256 MiB, कुल संयुक्त मीडिया 512 MiB।
- **फ़्रेम आर्काइव:** अधिकतम 8 GiB आर्काइव (SAM 2: 1024×1024 फ़्रेम, 16 MiB/फ़्रेम; 3D ट्रैकिंग: 64 MiB/JPEG फ़्रेम)।

AGPL और मॉडल वेट शर्तों के लिए [लाइसेंस](licenses.md) देखें।
