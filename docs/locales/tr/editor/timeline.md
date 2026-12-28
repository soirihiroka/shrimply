# Zaman Çizelgesi

## İzler

| İz | İçerik |
| --- | --- |
| Video | Görüntü kayıtları, resimler, metin, şekiller, Paint çizimleri, 3D sahneler ve prosedürel klipler. Üstteki izler alttakilerin üzerine çizilir. |
| Ses | Müzik, diyaloglar, kayıtlar ve üretilen konuşmalar. |
| Altyazılar | Videoda işleyebileceğiniz veya [ayrı olarak dışa aktarabileceğiniz](export.md#captions-and-plain-text) zamanlamalı altyazılar. |
| Yorumlar | Önizleme ve dışa aktarma dışında tutulan, renk kodlu zaman çizelgesi notları. |

Oynatma kafasına medya yerleştirmek için bir iz başlığındaki <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="Ekle"> **Ekle**
düğmesine tıklayın (veya dosya yöneticinizden ya da Medya Havuzundan dosya sürükleyin). Aynı türden birden fazla iz seçiliyse
dosya her birine eklenir. Yeni oluşturulan öğeler o izdeki bir sonraki klipten önce
durur.

Altyazıları düzenlenebilir metne dönüştürmek için bir veya daha fazla altyazı seçin, birine sağ tıklayın ve **Metin Kliplerine Dönüştür** seçeneğini seçin. Seçilen her altyazı, kaynak izi için yeni bir video izine taşınır ve başlangıç ile bitiş zamanlarını korur. Seçilmeyen altyazılar yerinde kalır.

Tüm bir altyazı izini değiştirmek için başlığına sağ tıklayın ve **Video İzine Dönüştür** seçeneğini seçin. Dönüştürülen metin videoda görünür ve artık altyazı dışa aktarımlarına dâhil edilmez. Geri Al orijinal altyazıları geri yükler.

## Araç çubuğu ve sürükleme çarpışma modları

Zaman çizelgesinin en sol kenarındaki dikey çubuk yapışmayı,
işaretçi araçlarını ve sürüklenen bir klip mevcut kliplerle çakıştığında ne olacağını kontrol eder:

| Grup | Araç | Kısayol | Davranış |
| --- | --- | --- | --- |
| Yapışma | Mıknatıs | <kbd>N</kbd> | Taşımaları, kırpmaları ve kesimleri oynatma kafasına, klip kenarlarına, yineleme döngülerine ve [algılanan vuruşlara](#beat-detection) yapıştırır. |
| İmleç | İşaretçi | <kbd>V</kbd> | Klipleri seçer, sürükler ve kırpar (<kbd>Alt+X</kbd> İşaretçi ve Kes arasında geçiş yapar). |
| İmleç | Kes | <kbd>C</kbd> | Klibi o karede bölmek için klibe tıklayın. |
| Sürükleme modu | Üzerine Yaz / Ekle | <kbd>Alt+O</kbd> | Bir klibi bıraktığınız yerde alttaki klipleri kırpar veya böler. |
| Sürükleme modu | Engelle | <kbd>Alt+B</kbd> | Sürüklenen klipleri aynı izdeki komşu kliplerde durdurur. |
| Sürükleme modu | Yeni İz | <kbd>Alt+N</kbd> | Çakışan bırakmaları üzerine yazmak yerine yeni bir ize yerleştirir. |

## Düzenleme, gruplar ve katlanmış sekanslar

- Kırpmak için bir klibin sol veya sağ kenarını sürükleyin, oynatma kafasında tüm
  izleri bölmek için <kbd>S</kbd> tuşuna basın (<kbd>Ctrl+K</kbd> / <kbd>⌘K</kbd> yalnızca seçili
  klipleri böler) veya klibin başını ya da sonunu oynatma kafasına dalgalı kırpmak için <kbd>Q</kbd> ve <kbd>W</kbd> tuşlarına basın.
- Klipleri seçin (veya bir izdeki boş bir aralığa tıklayın) ve silmek için <kbd>D</kbd> ya da
  <kbd>Delete</kbd> tuşuna basın; boşluğu kapatarak dalgalı silmek için <kbd>Shift+D</kbd> veya <kbd>Shift+Delete</kbd>
  kullanın. Masaüstünde bir ses klibine sağ tıklayıp **Sessizlikleri Kaldır** seçeneğini seçerek
  sessiz aralıkları otomatik olarak kesebilirsiniz.
- Klipleri birlikte hareket edecek şekilde gruplamak için <kbd>Ctrl+G</kbd> / <kbd>⌘G</kbd> tuşlarına basın
  (<kbd>Ctrl+Shift+G</kbd> / <kbd>⌘⇧G</kbd> grubu çözer).
- Seçili kliplere sağ tıklayıp **Sekansı Katla** seçeneğini seçerek bunları zaman çizelgesi içinde
  iç içe yerleştirin. Genişletilmiş bir katlanmış sekansın içinde sağ tıklayarak üste
  veya alta iz ekleyebilir, klipleri tekrar dışarı taşıyabilir ya da bağımsız bir kopya ayırmak için
  **Klasör Bağlantısını Kaldır** seçeneğini kullanabilirsiniz.

## Vuruş algılama

Shrimply, ritme uyumlu kurgu için ritim ve müzik kliplerini analiz edip zaman çizelgesi boyunca
ölçü ve vuruş çizgileri çizebilir.

![Her dördüncü vuruşta noktalı kesintisiz yeşil ölçü çizgileri ve kesikli yeşil vuruş çizgileri gösteren vuruş algılama ızgarası](../img/editor-beat-grid.svg)


### Vuruşa yapışmayı etkinleştirme

Vuruşa yapışma, klip bazlı analizi zaman çizelgesi yapışmasıyla birlikte kullanır:

1. Dosya tabanlı bir ses klibi seçin ve Denetçinin Efekt sekmesinde **Ritim Tespiti** seçeneğini
   etkinleştirin (veya zaman çizelgesindeki ses klibine sağ tıklayıp **Vuruş Algılamayı Etkinleştir**
   seçeneğini seçin).
2. Araç çubuğunda Mıknatıs (<kbd>N</kbd>) aracını açın.
3. Zaman çizelgesi menüsünü açmak için zaman cetvelinin solundaki başlığa sağ tıklayın.
   **Vuruşları göster** seçeneğinin açık olduğundan emin olun (varsayılan).

### Vuruş işaretlerini okuma ve temizleme

- Her 4. vuruş (bir ölçü), ses klibinde yeşil bir nokta ile izler boyunca kesintisiz yeşil bir çizgi çizer;
  ara vuruşlar kesikli yeşil çizgiler çizer. Uzaklaştırdıkça önce vuruş çizgileri,
  geniş yakınlaştırma düzeylerinde ise ölçü çizgileri gizlenir.
- İşaretler klibin [oynatma hızını](effects.md#built-in-clip-cards) (ters oynatma dahil)
  ve yineleme modunu otomatik olarak takip eder ve proje kare ızgarasına
  oturur.
- Düzenli nabzı olmayan klipler *Güvenilir vuruş algılanmadı* uyarısı verir. Vuruş işaretleri
  otomatiktir ve elle sürüklenemez; bunları temizlemek için klipte **Ritim Tespiti** seçeneğini
  kapatın.

## Kayıt ve canlı yakalama

- Oynatma kafasını başlangıç zamanına taşıyın ve bir video veya ses izi başlığındaki Kayıt simgesine tıklayın. Oynatma, yakalama sırasında çalışır ve o izdeki bir sonraki klipten önce otomatik olarak durur.
- Mikrofon girişleri, **Ekran Kaydı** (masaüstü) veya kamera girişleri (web) arasında seçim yapmak için bir izin Kayıt simgesine sağ tıklayın.
- Zaman çizelgesine yeniden kullanılabilir bir yakalama yuvası yerleştirmek ve kaydı Denetleyici üzerinden kontrol etmek için **Ekle → Klip ekle… → Canlı Video** veya **Canlı Mikrofon** seçeneğini seçin.
- Android'de bir **Canlı Video** klibi seçin ve **Canlı Giriş** altında bir kamera seçin. Yerel bir proje için **Kamerayı Etkinleştir**, paylaşılan bir proje için **Kamerayı Projeyle Paylaş** seçeneğine dokunun. Kamera erişimine izin verin ve **Klip Kaydet** düğmesine dokunun. Yakalama yalnızca video içerir. Düzenleyiciden ayrılmak kamerayı durdurur.

## Klavye kısayolları ve ön ayarlar

Dokuz kapsamın tamamında atamaları arayıp özelleştirmek veya `shrimply-shortcuts.toml` dosyalarını
içe ve dışa aktarmak için <kbd>Ctrl+?</kbd> / <kbd>⌘?</kbd> tuşlarına basın (ya da proje menüsünden
**Kısayollar** seçeneğini seçin). Ön ayar seçici Shrimply (varsayılan), Premiere Pro, DaVinci Resolve,
Final Cut Pro, Kdenlive, VEGAS Pro, CapCut, Windows ve Bog seçeneklerini içerir.

| Varsayılan kısayol | İşlem |
| --- | --- |
| <kbd>Space</kbd>, <kbd>K</kbd>, <kbd>L</kbd> | Oynat/Duraklat, Duraklat ve İleri Oynat (hızı artırmak için <kbd>L</kbd> tuşuna tekrar basın) |
| <kbd>Left</kbd> / <kbd>Right</kbd> (±5 için <kbd>Shift</kbd>) | 1 kare (veya 5 kare) ilerle / geri git |
| <kbd>Up</kbd> / <kbd>Down</kbd> | Önceki veya sonraki düzenleme noktasına atla |
| <kbd>S</kbd> / <kbd>Ctrl+K</kbd> (<kbd>⌘K</kbd>) | Tüm izleri böl / seçili klipleri oynatma kafasında böl |
| <kbd>Q</kbd> / <kbd>W</kbd> | Klip başını veya sonunu oynatma kafasına dalgalı kırp |
| <kbd>D</kbd> / <kbd>Shift+D</kbd> | Seçimi veya boşluğu sil / seçimi dalgalı sil |
| <kbd>Ctrl+D</kbd> (<kbd>⌘D</kbd>) / <kbd>Ctrl+R</kbd> (<kbd>⌘R</kbd>) | Seçimi çoğalt / klip hızını değiştir |
| <kbd>Ctrl+Shift+V</kbd> (<kbd>⌘⇧V</kbd>) | Seçili kliplerde Özellikleri Değiştir |
| <kbd>Z</kbd> / <kbd>F11</kbd> (<kbd>⌘⌃F</kbd>) | Zaman çizelgesi yakınlaştırmasını / tam ekran önizlemeyi aç-kapat |
