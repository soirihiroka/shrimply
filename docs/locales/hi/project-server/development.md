# प्रोजेक्ट सर्वर विकास

## सोर्स से चलाएँ

अपने शेल में [सर्वर क्रेडेंशियल](install.md#run-with-docker) एक्सपोर्ट करें और
रिपॉज़िटरी रूट से यह चलाएँ।

```console
$ make dev-project-server
```

सर्वर `127.0.0.1:27486` पर बाइंड होता है (लूपबैक पर LAN डिस्कवरी अक्षम रहती है)
और डेटा को `target/project-server-dev.sqlite` तथा
`target/project-server-dev.sqlite.blobs/` में संग्रहीत करता है।
प्रोटोकॉल 6 प्रोजेक्ट्स के लिए एक नया स्टोरेज वॉल्यूम उपयोग करें। Rust सर्वर को लिंट करने के लिए `make project-server-check` चलाएँ।

## Docker इमेज बनाएँ

रिपॉज़िटरी रूट से कंटेनर बिल्ड करें। सर्वर `project-server/` के अंतर्गत अपने स्वयं के Cargo
वर्कस्पेस और लॉकफ़ाइल का उपयोग करता है।

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

`SHRIMPLY_BUILD_GIT_HASH` पास करने से `--build-info` और `GET /v1` भर जाते हैं ताकि
रिमोट रखरखाव स्टेज किए गए बिल्ड को सत्यापित कर सके। अपनी [Compose फ़ाइल या Docker कमांड](install.md#run-with-docker) में
इमेज के रूप में `shrimply-project:local` का उपयोग करें।
