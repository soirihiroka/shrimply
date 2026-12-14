# Proje Sunucusu Kurulumu

## Docker ile çalıştırma

Kimlik bilgileriyle `project-server.env` dosyasını oluşturun (bu hesap sunucudaki tüm projelere erişir):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

`compose.yaml` dosyasını `project-server.env` yanına kaydedin ve `docker compose up -d` ile başlatın:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:dev
    restart: unless-stopped
    env_file:
      - project-server.env
    ports:
      - "127.0.0.1:27486:27486"
    volumes:
      - shrimply-projects:/data

volumes:
  shrimply-projects:
```

Bu yapılandırma, yerel kullanım veya ters vekil sunucu için `127.0.0.1:27486` adresine bağlanır. DNS-SD keşfi ile doğrudan yerel ağ erişimi için `ports` yerine `network_mode: host` kullanın ve Docker'ın kapsayıcı kimliğini bildirmemesi için `SHRIMPLY_PROJECT_SERVER_NAME` değerini ayarlayın.

## Depolama

Sunucu, `/data/projects.sqlite` (üst veriler ve gömülü metinler) ile birlikte `/data/projects.sqlite.blobs/` (veritabanı yoluna `.blobs` eklenerek türetilen içerik adresli medya) dizinini saklar.

Adlandırılmış bir birim yerine ana bilgisayar dizinlerini bağlamak için bu dizinleri kapsayıcı UID/GID `10001` tarafından yazılabilir hale getirin (ör. `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) ve `/data` konumuna bağlayın (isteğe bağlı olarak `/data/projects.sqlite.blobs` konumuna ikinci bir disk bağlayabilirsiniz). Her iki yolu birlikte yedeklemeden veya taşımadan önce sunucuyu durdurun.

## Yapılandırma

### Ortam değişkenleri

| Değişken | Zorunlu | Varsayılan | Açıklama |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Evet | — | Oturum açma kullanıcı adı (boş olamaz, `:` içeremez). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Evet | — | Oturum açma parolası (boş olamaz). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | Hayır | Ana bilgisayar adı | `GET /v1`, katalog ve yerel ağ keşfi için görünen ad (en fazla 80 karakter). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | Hayır | Açık (geri döngü dışı) | Yerel ağ DNS-SD keşfini (`_shrimply._tcp.local.`) devre dışı bırakmak için `0` yapın. |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | Hayır | Kapalı | Uzaktan yeniden başlatma/yükseltme için `packaging/project-server-maintenance.py` tarafından kullanılan Unix soket yolu. |
| `SHRIMPLY_BUILD_GIT_HASH` | Hayır | — | `GET /v1` ve `--build-info` tarafından bildirilen 40 karakterlik commit SHA değeri (uzaktan bakım için gereklidir). |

### CLI argümanları

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

- `LISTEN_ADDRESS` varsayılan olarak `0.0.0.0:27486` değerini alır.
- `DATABASE_PATH` Docker'da varsayılan olarak `/data/projects.sqlite` değerini alır.
- `--version` ve `--build-info` sürüm/protokol üst verilerini yazdırıp çıkar.

## Shrimply üzerinden bağlanma

1. **Ayarlar → Sunucular → Proje Sunucuları** bölümünden sunucu URL'sini (ör. `http://127.0.0.1:27486`) ekleyin ve oturum açın (veya `shrimply project login` kullanın). Yalın ana bilgisayar adlarında önce HTTPS, ardından `27486` numaralı bağlantı noktasında HTTP denenir.
2. Başlatıcıdan [paylaşılan bir proje oluşturun veya açın](index.md#shared-projects).

Bir ters vekil sunucu arkasında HTTPS sonlandırması yapın ve `GET /v1`, `/shrimply.project.v4.ProjectSignIn/*` ve `/shrimply.project.v4.ProjectService/*` yollarını şifresiz HTTP/2 üzerinden iletin (URL yol ön eklerini kaldırarak).

## Uzaktan yeniden başlatma ve yükseltme

Bir Linux Docker Compose ana bilgisayarında bakım yöneticisini çalıştırın:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

`./project-server-maintenance:/maintenance` dizinini kapsayıcıya bağlayın (soket dosyasının kendisini değil), `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` değerini ayarlayın ve ters vekil sunucu kullanıyorsanız `/shrimply.project.maintenance.v1.ProjectMaintenance/*` yolunu iletin.

| Seçenek | Varsayılan | Açıklama |
| --- | --- | --- |
| `--compose-file` | Zorunlu | `compose.yaml` dosyasının yolu. |
| `--socket` | Zorunlu | Unix soketi için ana bilgisayar yolu. |
| `--service` | `shrimply-project-server` | Compose hizmet adı. |
| `--server-uid` | `10001` | Sokete bağlanmasına izin verilen ana bilgisayar UID'si. |
| `--pull` | Kapalı | Yükseltmeler için kayıt defterini her 5 dakikada bir yoklar (aksi halde yeniden başlatmalar için yerel görüntüyü her 15 saniyede bir denetler). |
