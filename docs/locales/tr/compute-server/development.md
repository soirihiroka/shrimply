# Hesaplama Sunucusu Geliştirme

Python 3.14 ve `uv` gerektirir. Depo kök dizininden:

```console
$ make dev-compute-server
$ make compute-server-check
```

## Docker görüntüsünü derleme

```console
$ docker build -t shrimply-compute:local compute-server
```

CUDA 13.0 sürümü için `--build-arg CUDA_VERSION=13.0` parametresini geçin. HTTP/MessagePack API'si için [Nasıl Çalışır](index.md) sayfasına bakın.
