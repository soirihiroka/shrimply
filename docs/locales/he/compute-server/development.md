# פיתוח שרת החישוב

דורש Python 3.14 ו-`uv`. משורש המאגר:

```console
$ make dev-compute-server
$ make compute-server-check
```

## בניית תמונת Docker

```console
$ docker build -t shrimply-compute:local compute-server
```

העבירו `--build-arg CUDA_VERSION=13.0` עבור גרסת CUDA 13.0. ראו [כיצד הוא עובד](index.md) עבור ממשק ה-HTTP/MessagePack API.
