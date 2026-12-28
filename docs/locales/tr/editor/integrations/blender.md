# Blender

Masaüstünde Shrimply, `.blend` dosyalarını doğrudan zaman çizelgesinde incelemek
ve işlemek (render) için yerel bir Blender kurulumu kullanır. Blender kaynakları
inceleme veya işlemeden önce onay gerektirir; bkz.
[Kaynak güveni](../integrations.md#source-trust).

Blender sahneleri yalnızca yerel masaüstü projelerinde çalışır ve paylaşılan [Project Server](../../servers/project-server.md) projeleriyle veya [web düzenleyiciyle](../web.md) uyumlu değildir. Blender yerel olarak çalıştığından ve `.blend` dosyaları harici dokulara, bağlı kütüphanelere ve proje sunucusu dışındaki diğer dosyalara bağımlı olabileceğinden, paylaşılan bir projeye eklemeden önce Blender sahnelerini medya dosyalarına işleyin.

## Kurulum

macOS'ta Shrimply varsayılan olarak
`/Applications/Blender.app/Contents/MacOS/Blender` konumunu kontrol eder. Başka
bir kurulum seçmek (veya Linux ve Windows'ta Blender'ı kurmak) için
**Ayarlar → Entegrasyonlar** bölümünü açın, Blender altında **Seç…** düğmesine
tıklayın ve Blender yürütülebilir dosyasını seçin. Seçilen Blender sürümü
`.blend` dosyanızı (sıkıştırılmış `.blend` dosyaları dahil) desteklemelidir.

## Zaman çizelgesinde sahne kullanma

Bir `.blend` dosyasını video izine sürükleyin veya **Ekle → Medya İçe Aktar…**
seçeneğini seçin. Denetçide sahnesini, görünüm katmanını, kamerasını ve önizleme
ayarlarını belirlemek için klibi seçin.
