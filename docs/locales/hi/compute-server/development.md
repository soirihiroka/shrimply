# कंप्यूट सर्वर विकास

इसके लिए Python 3.14 और `uv` आवश्यक हैं। रिपॉज़िटरी रूट से:

```console
$ make dev-compute-server
$ make compute-server-check
```

## Docker इमेज बनाएँ

```console
$ docker build -t shrimply-compute:local compute-server
```

CUDA 13.0 वेरिएंट के लिए `--build-arg CUDA_VERSION=13.0` पास करें। HTTP/MessagePack API के लिए [यह कैसे काम करता है](index.md) देखें।
