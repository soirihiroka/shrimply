# Proje Sunucusu

Paylaşılan Shrimply projelerini, revizyon geçmişini, eşitlenen medyayı ve canlı
yakalama oturumlarını yerel veya uzak bir makinede barındırın (varsayılan
bağlantı noktası `27486`).

## Docker Compose ile çalıştırma

Kimlik bilgileriyle `project-server.env` dosyasını oluşturun (bu hesap
sunucudaki tüm projelere erişir):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

`compose.yaml` dosyasını `project-server.env` yanına kaydedin ve kapsayıcıyı
`docker compose up -d` ile başlatın:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:tumbleweed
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

Bu yapılandırma yerel erişim veya ters vekil sunucu için `127.0.0.1:27486`
adresine bağlanır. Otomatik DNS-SD keşfiyle doğrudan LAN erişimi için `ports`
yerine `network_mode: host` kullanın ve Docker’ın kapsayıcı kimliğini
duyurmaması için `SHRIMPLY_PROJECT_SERVER_NAME` değişkenini ayarlayın.

## Shrimply'yi bağlama

1. **Ayarlar → Sunucular → Proje Sunucuları** bölümünü açın, sunucu URL’sini
   (örneğin `http://127.0.0.1:27486`) ekleyin ve oturum açın; ya da
   [CLI](../editor/cli.md) üzerinden `shrimply project login` komutunu
   çalıştırın. Yalın ana makine adları önce HTTPS’yi, ardından `27486` bağlantı
   noktasında HTTP’yi dener.
2. Yeni proje oluştururken **Konum** altından sunucuyu seçin veya başlatıcıdan
   mevcut bir paylaşılan projeyi açın.

Bir ters vekil sunucunun arkasında HTTPS’yi sonlandırın ve herhangi bir URL yol
ön ekini kaldırarak `GET /v1`, `/shrimply.project.v4.ProjectSignIn/*` ile
`/shrimply.project.v4.ProjectService/*` yollarını düz metin HTTP/2 üzerinden
iletin.

## Paylaşılan projeler ve sürüm geçmişi

İş birliği yapanlar bağımsız oynatma çubuklarını ve seçimlerini korur.
Çakışmayan düzenlemeler otomatik olarak en son revizyonla birleştirilir; etkin
düzenleme için sunucu bağlantısı gerekir.

- Bağımsız bir `.shrimp` dosyası ile yanındaki `.media` klasörünü dışa aktarmak
  için **Farklı Kaydet** seçeneğini kullanın (ikisini birlikte taşıyın).
- Paylaşılan bir projeye eklemeden önce [Blender](../editor/integrations/blender.md)
  ve [Manim](../editor/integrations/manim.md) sahnelerini medya dosyalarına
  işleyin.
- **Ayarlar → Önbellek → Temizle**, sunucu depolamasını etkilemeden yerel olarak
  indirilen medyayı ve sabitlenmiş uzak Ebi varlıklarını kaldırır.

### CLI sürüm geçmişi

Shrimply ve proje sunucusunu birlikte yükseltin. CLI’de paylaşılan bir projeyi
`SERVER_URL#PROJECT_UUID` biçimiyle belirtin:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Geri yüklenen revizyonu yeni baş (head) olarak yayımlamak için `--dry-run`
seçeneğini kaldırın (bu sırada daha yeni düzenlemeler gelmişse `--expected-head`
işlemi iptal eder).

### Gömülü proje metin dosyaları

Projeler, büyük/küçük harf duyarlı yollar altında betikler ve metin verileri
gömebilir:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Gömülü Ebi betikleri proje dosya ağacı içindeki göreli içe aktarmaları çözer ve
paylaşılan bir Ebi betiğinin getirdiği uzak HTTP varlıkları tüm iş birliği
yapanlar için sunucuda sabitlenir.

## Depolama, yapılandırma ve yükseltmeler

Kapsayıcı, `/data/projects.sqlite` dosyasını `/data/projects.sqlite.blobs/`
yanında saklar. Adlandırılmış bir birim yerine ana makine dizinlerini bağlamak
(bind-mount) için bunları UID/GID `10001` tarafından yazılabilir yapın (örneğin
`sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) ve `/data` konumuna
bağlayın. Her iki yolu birlikte yedeklemeden veya taşımadan önce sunucuyu
durdurun.

### Ortam değişkenleri ve CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

`LISTEN_ADDRESS` varsayılan olarak `0.0.0.0:27486`; Docker’da `DATABASE_PATH`
varsayılan olarak `/data/projects.sqlite` değerindedir (`--version` ve
`--build-info` sürüm üst verilerini yazdırır ve çıkar).

| Değişken | Zorunlu | Varsayılan | Açıklama |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Evet | Yok | Oturum açma kullanıcı adı (boş olamaz, `:` içeremez). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Evet | Yok | Oturum açma parolası (boş olamaz). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | Hayır | Ana makine adı | Katalog ve LAN keşfi için görünen ad (en fazla 80 karakter). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | Hayır | Açık (loopback dışı) | LAN DNS-SD (`_shrimply._tcp.local.`) keşfini devre dışı bırakmak için `0` olarak ayarlayın. |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | Hayır | Kapalı | Uzaktan yeniden başlatma/yükseltme için `packaging/project-server-maintenance.py` Unix soket yolu. |
| `SHRIMPLY_BUILD_GIT_HASH` | Hayır | Yok | Uzaktan bakım doğrulaması için gerekli 40 karakterlik commit SHA değeri. |

### Uzaktan yeniden başlatma ve yükseltme

Bir Linux Docker Compose ana makinesinde bakım yöneticisini Compose’un yanında
çalıştırın:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Kapsayıcıya `./project-server-maintenance:/maintenance` dizinini bağlayın
(soket dosyasının kendisini değil dizini bağlayın),
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock`
değişkenini ayarlayın ve ters vekil sunucu kullanıyorsanız
`/shrimply.project.maintenance.v1.ProjectMaintenance/*` yolunu iletin.

| Seçenek | Varsayılan | Açıklama |
| --- | --- | --- |
| `--compose-file` | Zorunlu | `compose.yaml` dosyasının yolu. |
| `--socket` | Zorunlu | Unix soketi için ana makine yolu. |
| `--service` | `shrimply-project-server` | Compose hizmet adı. |
| `--server-uid` | `10001` | Sokete bağlanmasına izin verilen ana makine UID’si. |
| `--pull` | Kapalı | Yükseltmeler için her 5 dakikada bir kayıt defterini yoklar (aksi hâlde yeniden başlatmalar için her 15 saniyede bir yerel görüntüyü denetler). |
