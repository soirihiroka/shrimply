# कंप्यूट सर्वर इंस्टॉलेशन

Shrimply के इन्फ़रेंस कार्यभार—स्पीच, OCR, सेगमेंटेशन, 3D ट्रैकिंग और
वीडियो जनरेशन—को लोकल या रिमोट Linux मशीन पर चलाएँ।

## Docker Compose के साथ चलाएँ

x86-64 Linux पर Compose के साथ Docker इंस्टॉल करें। GPU एक्सेस के लिए NVIDIA
Container Toolkit और [Docker Compose 2.30.0 या बाद का संस्करण](https://docs.docker.com/reference/compose-file/container-spec/#gpus) आवश्यक है।

[`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
को इसकी अपनी अलग डायरेक्टरी में सहेजें:

```docker-compose
name: server

services:
  server:
    image: ghcr.io/soirihiroka/shrimply-compute:${SHRIMPLY_SERVER_TAG:-dev}
    gpus: all
    network_mode: host
    volumes:
      - ./.docker/huggingface:/root/.cache/huggingface
      - ./.docker/pneuma/models:/app/models
    healthcheck:
      test: curl -fso /dev/null http://localhost:8787/
      interval: 10s
      timeout: 3s
      retries: 3
      start_period: 5m
```

सर्वर प्रारंभ करें:

```console
$ docker compose up -d
```

मॉडल पहली बार उपयोग होने पर डाउनलोड होते हैं। Compose Hugging Face कैश को
`compose.yaml` के साथ `.docker/huggingface` में रखता है। लोकल वॉइस रूपांतरण मॉडल
(`.safetensors` या `.pth`) `.docker/pneuma/models` में रखे जाते हैं।

### GPU और CPU

Compose डिफ़ॉल्ट रूप से **CUDA 12.6** इमेज का उपयोग करता है। Turing या नए
NVIDIA GPU और संगत ड्राइवर के साथ **CUDA 13.0** के लिए:

```console
$ SHRIMPLY_SERVER_TAG=dev-cuda13 docker compose up -d
```

केवल CPU उपयोग के लिए, `compose.yaml` से `gpus: all` हटा दें। वीडियो जनरेशन
और VGGT-SLAM कैमरा ट्रैकिंग के लिए CUDA आवश्यक है; स्पीच, OCR, सेगमेंटेशन और
COLMAP ट्रैकिंग CPU पर चल सकते हैं।

## Shrimply को कनेक्ट करें

**सेटिंग्स → सर्वर → इन्फ़रेंस सर्वर** में `http://127.0.0.1:8787`
या रिमोट होस्ट का URL जोड़ें, फिर **कंप्यूट** के अंतर्गत एक डिवाइस चुनें।

Compose होस्ट नेटवर्किंग का उपयोग करता है। एक्सेस को केवल विश्वसनीय क्लाइंट तक
सीमित रखें क्योंकि कंप्यूट API में कोई अंतर्निहित प्रमाणीकरण (authentication) नहीं है।

अनुरोध जीवनचक्र, क्षमताओं और सीमाओं के लिए [यह कैसे काम करता है](index.md) देखें,
और AGPL तथा मॉडल वेट शर्तों के लिए [लाइसेंस](licenses.md) देखें।
