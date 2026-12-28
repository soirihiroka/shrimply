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

Masaüstü veritabanları ve paylaşılan projeler aynı geçmiş grafiğini kullanır. Düzenleyicide **Proje Ayarları → Geçmiş** veya başlatıcıda **Özellikler → Geçmiş** bölümünü açın. Grafik tüm dalları en yeni revizyon en üstte olacak şekilde gösterir. Her nokta bir revizyondur. Bir dalın nereden başladığını görmek için renkli çizgiyi aşağı doğru takip edin. **HEAD** açık dalı, yıldız ise varsayılan dalı işaretler.

Açıklamasını ve üst öğesinden bu yana yapılan değişiklikleri grafiğin altında görmek için bir revizyon seçin. Düzenlenen her özellik eski ve yeni değerleri birlikte gösterir, örneğin **Tuval genişliği** 1920 → 1080. Oraya atlamak için kenar çubuğundan bir dal veya kontrol noktası seçin. O revizyonla çalışmak için bir satıra sağ tıklayın veya **⋮** menüsünü açın. **Buradan Karşılaştır**, karşılaştırmayı durdurana kadar seçili revizyonu başlangıç noktası olarak kullanır.

Düzenlemeleri genişletmek veya daraltmak için okları kullanın. Bir çatallanma noktası, grubu daraltıldığında bile görünür kalır. Grafik, devralınan düzenlemeleri yalnızca yapıldıkları dalda bir kez gösterir.

- **Önizleme**, ayrı bir masaüstü penceresinde salt okunur bir kopya açar.
- **Sürüme geç**, herhangi bir revizyonun düzenlenebilir bir kopyasını açar. Kaydettiğiniz ilk değişiklik o revizyonda bir dal oluşturur. Düzenleme yapmadan kapatmak yeni bir dal bırakmaz.
- Dalını açmak, yeniden adlandırmak veya **Varsayılan Yap** seçeneğini kullanmak için bir revizyon seçin. Varsayılanı değiştirmek gelecekteki açılışları etkiler. Bir dalda hâlihazırda çalışan düzenleyiciler orada kalır.
- **Kontrol Noktası Oluştur…** bir revizyona başlık ve isteğe bağlı açıklama verir. Bir kontrol noktası, ortak çalışanların çalışmaları da dâhil olmak üzere önceki kontrol noktasından bu yana yapılan her düzenlemeyi gruplar. Sonraki düzenlemeler dal ucunda bir grup oluşturur. Tek bir düzenlemeyi karşılaştırmak, ona geçiş yapmak veya üzerinde kontrol noktası oluşturmak için herhangi bir grubu genişletin. Genişletme yalnızca sizin görünümünüze özeldir.
- Bir kontrol noktası, kendi revizyonunu içeren her dalda görünür. Örneğin, doğrusal bir geçmişte 10 ve 30 numaralı revizyonlardaki kontrol noktalarının arasına 20 numaralı revizyonda bir kontrol noktası eklemek, grubu 11–20 ve 21–30 olarak böler. Kaldırmak grupları yeniden birleştirir. Her revizyon erişilebilir kalır.

Aynı daldaki ortak çalışanlar bağımsız oynatma kafalarına ve seçimlere sahiptir. Shrimply uyumlu düzenlemeleri en son revizyona otomatik olarak uygular. Eşzamanlı düzenlemeler çakışırsa **Yeni Dal Olarak Kaydet** taslağınızı ayrı bir dalda korur ve onu açar. **Dalı Yeniden Yükle**, taslağınızı paylaşılan sürümle değiştirmeden önce onay ister. Etkin düzenleme bir sunucu bağlantısı gerektirir. Her revizyonun en fazla bir üst öğesi vardır. Dallar arası birleştirme yoktur.

- **Farklı Kaydet…** geçerli paylaşılan revizyonu yeni bir yerel `.shrimplydb` projesi veya `.shrimp` anlık görüntüsü olarak kaydeder. Sunucu geçmişi sunucuda kalır. Bitişik `.media` klasörünü kaydedilen dosyayla birlikte tutun.
- [Blender](../editor/integrations/blender.md) ve [Manim](../editor/integrations/manim.md) sahneleri yalnızca yerel masaüstü projelerinde desteklenir—harici yerel araçlar çalıştırırlar ve sunucuda paketlenmeyen yerel içe aktarmalara veya harici varlıklara dayanırlar. Paylaşılan bir projeye eklemeden önce bunları medya dosyalarına işleyin.
- **Ayarlar → Önbellek → Temizle**, sunucu depolama alanını etkilemeden yerel olarak indirilen medyaları ve sabitlenmiş uzak Ebi varlıklarını kaldırır.

### CLI sürüm geçmişi

Shrimply'yi ve proje sunucusunu birlikte yükseltin. Varsayılan dalını izlemek için CLI'da paylaşılan bir projeye `SERVER_URL#PROJECT_UUID` ile adres verin.

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history branches
shrimply --project "$shared_project" project history list --grouped
shrimply --project "$shared_project" project history checkout --revision 8
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history checkpoint --revision 12 --name 'Review cut' --description 'Trimmed the opening scene'
shrimply --project "$shared_project" --dry-run project history remove-checkpoint --revision 12
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

O dalda kalmak için `checkout` veya `branches` komutundan dönen `target` değerini sonraki `--project` argümanı olarak kullanın. Her geçiş yeni bir hedef oluşturur. Düzenlemeye devam etmek için aynı hedefi yeniden kullanın. `branches` komutundan alınan dal kimliğiyle `project history rename-branch --branch UUID --name NAME` ve `project history make-default --branch UUID` komutlarını kullanın. Her düzenlemeyi listelemek için `--grouped` parametresini atlayın.

Geri yüklenen revizyonu yeni bir baş olarak yayımlamak için `restore` komutunda `--dry-run` parametresini atlayın (`--expected-head`, bu sırada daha yeni düzenlemeler gelmişse işlemi iptal eder).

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

Kapsayıcı `/data/projects.sqlite` dosyasını `/data/projects.sqlite.blobs/` ile birlikte saklar. Adlandırılmış bir birim yerine ana bilgisayar dizinlerini bind-mount ile bağlamak için bunları UID/GID `10001` tarafından yazılabilir yapın (örneğin `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) ve `/data` konumuna bağlayın. Her iki yolu birlikte yedeklemeden veya taşımadan önce sunucuyu durdurun.

Proje protokolü 7 için düzenleyiciyi ve sunucuyu birlikte yükseltin. İlk başlatmadan önce her iki yolu da yedekleyin. Yükseltme, mevcut revizyonları **Main** dalına yerleştirir, kimliklerini korur ve mevcut sürüm adlarını kontrol noktalarına dönüştürür. Geri almak için yükseltme öncesi veritabanını ve blobları birlikte geri yükleyin.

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
