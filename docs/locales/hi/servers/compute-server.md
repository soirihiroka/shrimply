# कंप्यूट सर्वर

स्थानीय या रिमोट x86-64 Linux मशीन पर Shrimply के स्पीच, OCR, वीडियो सेगमेंटेशन,
3D कैमरा ट्रैकिंग और वीडियो जनरेशन मॉडल चलाएँ। एडिटर UI में, कंप्यूट सर्वर
**सेटिंग्स → सर्वर → इन्फ़रेंस सर्वर** के अंतर्गत दिखाई देते हैं।

## Docker Compose के साथ चलाएँ

x86-64 Linux पर Compose के साथ Docker इंस्टॉल करें। GPU त्वरण के लिए NVIDIA
Container Toolkit और
[Docker Compose 2.30.0 या उसके बाद का संस्करण](https://docs.docker.com/reference/compose-file/container-spec/#gpus)
आवश्यक है।

[`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
को उसकी अपनी डायरेक्टरी में सहेजें:

```docker-compose
name: server

services:
  server:
    image: ghcr.io/soirihiroka/shrimply-compute:${SHRIMPLY_SERVER_TAG:-tumbleweed}
    gpus: all
    network_mode: host
    environment:
      SHRIMPLY_SERVER_PORT: ${SHRIMPLY_SERVER_PORT:-27487}
    volumes:
      - ./.docker/huggingface:/root/.cache/huggingface
      - ./.docker/pneuma/models:/app/models
    healthcheck:
      test: curl -fso /dev/null http://localhost:$${SHRIMPLY_SERVER_PORT}/
      interval: 10s
      timeout: 3s
      retries: 3
      start_period: 5m
```

कंटेनर शुरू करें:

```console
$ docker compose up -d
```

पहली बार उपयोग करने पर मॉडल `compose.yaml` के पास `.docker/huggingface` में
डाउनलोड होते हैं। स्थानीय Pneuma वॉइस कन्वर्ज़न वेट्स (`.safetensors` या `.pth`)
को `.docker/pneuma/models` में रखें।

### GPU और CPU इमेज

- - CUDA 12.6 डिफ़ॉल्ट इमेज है (`tumbleweed`, या Dev चैनल के लिए `dev`)।
- CUDA 13.0 (संगत ड्राइवर के साथ Turing या नए NVIDIA GPU के लिए):

```console
$ SHRIMPLY_SERVER_TAG=tumbleweed-cuda13 docker compose up -d
```

- `compose.yaml` से `gpus: all` हटाएँ। स्पीच, OCR, SAM 2 सेगमेंटेशन और COLMAP
  कैमरा ट्रैकिंग CPU पर चलते हैं; वीडियो जनरेशन और VGGT-SLAM के लिए CUDA आवश्यक है।

## Shrimply को कनेक्ट करें

1. **सेटिंग्स → सर्वर → इन्फ़रेंस सर्वर** खोलें और `http://127.0.0.1:27487` (या
   रिमोट होस्ट का URL) जोड़ें।
2. **कंप्यूट** के अंतर्गत सक्रिय डिवाइस (`cuda:0`, `cpu` आदि) चुनें।

Compose होस्ट नेटवर्किंग का उपयोग करता है और सर्वर में कोई अंतर्निहित प्रमाणीकरण
नहीं है, इसलिए पोर्ट `27487` को विश्वसनीय क्लाइंट तक सीमित रखें या इसे प्रमाणित
प्रॉक्सी के पीछे रखें।

## समर्थित वर्कलोड

एडिटर में प्रत्येक टूल का उपयोग करने के लिए [स्थानीय AI](../editor/integrations/local-ai.md)
देखें, और AGPLv3 व मॉडल वेट शर्तों के लिए
[लाइसेंस](../licenses.md#compute-server-and-model-weights) देखें।

| एडिटर टूल | मॉडल | डिवाइस |
| --- | --- | --- |
| ट्रांस्क्राइब (स्पीच-टू-टेक्स्ट कैप्शन) | Parakeet, Qwen3 ASR, Whisper, Distil-Whisper | CUDA या CPU |
| टेक्स्ट टू स्पीच और जनरेट स्पीच | Qwen3 TTS, IndexTTS 2 / 2.5 | CUDA या CPU |
| वॉइस चेंज ऑडियो मॉडिफ़ायर | Pneuma (स्थानीय `.safetensors` / `.pth` वेट्स) | CUDA या CPU |
| रुके हुए प्रीव्यू में टेक्स्ट चयन (OCR) | PP-OCRv6-small | CUDA या CPU |
| Segment Anything 2 रास्टर मॉडिफ़ायर | SAM 2.1 (Tiny, Small, Base+, Large) | CUDA या CPU |
| 3D क्लिप पर 3D कैमरा ट्रैकिंग | COLMAP (CUDA या CPU), VGGT-SLAM (केवल CUDA) | CUDA या CPU |
| वीडियो जनरेशन क्लिप | MiniMax H3, Wan 2.1 / 2.2 | केवल CUDA |
