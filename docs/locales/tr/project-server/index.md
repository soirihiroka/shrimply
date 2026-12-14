# Nasıl Çalışır

`shrimply-project-server`, paylaşılan Shrimply projelerini, revizyon geçmişini, içerik adresli medyaları ve canlı yakalama oturumlarını HTTP/2 üzerinde gRPC aracılığıyla barındırır (protokol 6, varsayılan bağlantı noktası `27486`).

- **`GET /v1`**, oturum açmadan önce uyumluluk denetimleri için protokol sürümünü, derleme sürümünü, Git revizyonunu ve sunucu adını bildirir.
- **Yerel ağ keşfi**, `SHRIMPLY_PROJECT_SERVER_DISCOVERY=0` ayarlanmadığı sürece geri döngü olmayan adreslerde DNS-SD üzerinden `_shrimply._tcp.local.` duyurusu yapar.
- **Depolama**, üst verileri, revizyonları ve gömülü metin dosyalarını tek bir SQLite veritabanında; tekilleştirilmiş ikili medyaları ise `<database>.blobs/<sha256>` içinde saklar (devam ettirilebilir parçalı yüklemeler, bayt aralığı okumaları, paylaşılan dalga biçimi tepe noktaları). **Önbelleği temizle**, yerel olarak indirilen medyaları ve Ebi varlıklarını kaldırır.

## Paylaşılan projeler

Bir proje oluştururken **Konum** altından [proje sunucunuzu](install.md) seçin veya başlatıcıdan mevcut bir paylaşılan projeyi açın. Ortak çalışanlar bağımsız oynatma imleçlerini ve seçimlerini korur; çakışmayan düzenlemeler en son revizyonla birleştirilirken etkin düzenlemeler için sunucu bağlantısı gerekir.

Yerel bir `.shrimp` dosyası ve bitişik `.media` klasörü dışa aktarmak için **Farklı Kaydet**'i kullanın (ikisini birlikte taşıyın). Blender ve Manim kaynaklarını paylaşılan bir projeye içe aktarmadan önce medyaya işleyin. Sunucu ayrıca isteğe bağlı olarak bağlı ana bilgisayarlar arasında paylaşılan canlı yakalama akışlarını ve uzak kayıtları da aktarır.

## Sürüm geçmişi

Yayınlanan her düzenleme bir revizyon oluşturur. Shrimply ve proje sunucusunu birlikte yükseltin. CLI'da paylaşılan bir projeye `SERVER_URL#PROJECT_UUID` ile adres verin:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Geri yüklenen revizyonu yeni bir baş olarak yayınlamak için `--dry-run` bayrağını kaldırın (`--expected-head`, daha yeni düzenlemeler geldiyse geri yüklemeyi reddeder).

## Proje metin dosyaları

Projeler, büyük/küçük harfe duyarlı yollar altında betikler ve metin verileri gömebilir (en fazla 512 dosya, her biri 256 KiB, toplam 2 MiB). Özet denetimleri, eski yazma işlemlerinin eşzamanlı düzenlemelerin üzerine yazmasını önler:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Gömülü Ebi betikleri, proje dosya ağacı içindeki göreli içe aktarmaları çözümler; paylaşılan bir Ebi betiği tarafından getirilen uzak HTTP varlıkları tüm ortak çalışanlar için sunucuda sabitlenir.
