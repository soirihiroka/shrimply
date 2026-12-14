# Proje Sunucusu Geliştirme

## Kaynaktan çalıştırma

Kabuğunuzda [sunucu kimlik bilgilerini](install.md#run-with-docker) dışa aktarın ve
bunu depo kök dizininden çalıştırın.

```console
$ make dev-project-server
```

Sunucu `127.0.0.1:27486` adresine bağlanır (geri döngü arayüzünde yerel ağ keşfi
devre dışıdır) ve verileri `target/project-server-dev.sqlite` ile
`target/project-server-dev.sqlite.blobs/` konumlarında saklar. Protokol 6 projeleri
için yeni bir depolama birimi kullanın. Rust sunucusunu denetlemek için
`make project-server-check` komutunu çalıştırın.

## Docker görüntüsünü derleme

Kapsayıcıyı depo kök dizininden derleyin. Sunucu, `project-server/` altında kendi
Cargo çalışma alanını ve kilit dosyasını kullanır.

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

`SHRIMPLY_BUILD_GIT_HASH` geçirilmesi `--build-info` ve `GET /v1` uç noktalarını
doldurur; böylece uzaktan bakım mekanizması hazırlanan derlemeyi doğrulayabilir.
[Compose dosyanızda veya Docker komutunuzda](install.md#run-with-docker) görüntü
olarak `shrimply-project:local` kullanın.
