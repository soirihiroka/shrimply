# تطوير خادم الحوسبة

يتطلب Python 3.14 و`uv`. من جذر المستودع:

```console
$ make dev-compute-server
$ make compute-server-check
```

## بناء صورة Docker

```console
$ docker build -t shrimply-compute:local compute-server
```

مرّر `--build-arg CUDA_VERSION=13.0` للحصول على إصدار CUDA 13.0. راجع [آلية العمل](index.md) للاطلاع على واجهة برمجة تطبيقات HTTP/MessagePack.
