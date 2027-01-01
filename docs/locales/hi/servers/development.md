# सर्वर विकास

रिपॉज़िटरी रूट से `Makefile` के माध्यम से किसी भी सर्वर को चलाएँ या लिंट करें,
या Docker के साथ स्थानीय कंटेनर इमेज बनाएँ।

## प्रोजेक्ट सर्वर

### सोर्स से चलाएँ

अपने शेल में [सर्वर क्रेडेंशियल](project-server.md#run-with-docker-compose)
एक्सपोर्ट करें और चलाएँ:

```console
$ make dev-project-server
$ make project-server-check
```

`make dev-project-server` `127.0.0.1:27486` पर बाइंड होता है (लूपबैक पर LAN
डिस्कवरी अक्षम रहती है) और डेटा को `target/project-server-dev.sqlite` तथा
`target/project-server-dev.sqlite.blobs/` में लिखता है।

### Docker इमेज बनाएँ

प्रोजेक्ट सर्वर का अपना Cargo वर्कस्पेस और लॉकफ़ाइल `project-server/` के अंतर्गत
है। रिपॉज़िटरी रूट से बिल्ड करें:

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

`SHRIMPLY_BUILD_GIT_HASH` पास करने से `--build-info` और `GET /v1` भर जाते हैं
ताकि [रिमोट मेंटेनेंस](project-server.md#remote-restart-and-upgrade) स्टेज्ड
बिल्ड को सत्यापित कर सके।

## कंप्यूट सर्वर

### सोर्स से चलाएँ

Python 3.14 और `uv` आवश्यक हैं। रिपॉज़िटरी रूट से:

```console
$ make dev-compute-server
$ make compute-server-check
```

### Docker इमेज बनाएँ

```console
$ docker build --build-context shrimply=. -t shrimply-compute:local compute-server
```

CUDA 13.0 वेरिएंट के लिए `--build-arg CUDA_VERSION=13.0` पास करें।
