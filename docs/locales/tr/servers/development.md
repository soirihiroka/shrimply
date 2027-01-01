# Sunucu Geliştirme

Depo kökünden `Makefile` aracılığıyla her iki sunucuyu da çalıştırın ya da
denetleyin veya Docker ile yerel kapsayıcı görüntüleri derleyin.

## Proje Sunucusu

### Kaynaktan çalıştırma

Kabuğunuzda [sunucu kimlik bilgilerini](project-server.md#run-with-docker-compose)
dışa aktarın ve şunu çalıştırın:

```console
$ make dev-project-server
$ make project-server-check
```

`make dev-project-server`, `127.0.0.1:27486` adresine bağlanır (loopback
üzerinde LAN keşfi devre dışıdır) ve verileri `target/project-server-dev.sqlite`
ile `target/project-server-dev.sqlite.blobs/` konumlarına yazar.

### Docker görüntüsünü derleme

Proje sunucusunun `project-server/` altında kendi Cargo çalışma alanı ve kilit
dosyası vardır. Depo kökünden derleyin:

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

`SHRIMPLY_BUILD_GIT_HASH` değerinin geçirilmesi `--build-info` ve `GET /v1`
çıktılarını doldurur; böylece
[uzaktan bakım](project-server.md#remote-restart-and-upgrade) hazırlanan
derlemeleri doğrulayabilir.

## Hesaplama Sunucusu

### Kaynaktan çalıştırma

Python 3.14 ve `uv` gerektirir. Depo kökünden:

```console
$ make dev-compute-server
$ make compute-server-check
```

### Docker görüntüsünü derleme

```console
$ docker build --build-context shrimply=. -t shrimply-compute:local compute-server
```

CUDA 13.0 sürümü için `--build-arg CUDA_VERSION=13.0` argümanını geçin.
