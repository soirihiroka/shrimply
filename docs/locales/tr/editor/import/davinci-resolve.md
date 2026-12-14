# DaVinci Resolve

Bir DaVinci Resolve projesini (Proje Yöneticisi'nden dışa aktarılan `.drp`) veya
zaman çizelgesini (seçili zaman çizelgesinden dışa aktarılan `.drt`) açın. Resolve'dan
yapılan alternatif zaman çizelgesi dışa aktarımları için Shrimply ayrıca
[OpenTimelineIO](otio.md) (`.otio`),
[Final Cut Pro XML](final-cut-pro.md) (`.fcpxml`) ve
[eski Final Cut Pro 7 XML](premiere.md) (`.xml`) biçimlerini de kabul eder. MKV ve WebM
işleme hakkında bilgi için [İçe Aktar](../import.md#media-handling-on-import) bölümüne bakın.

Yalnızca aşağıdaki **Destekleniyor** ve **Yaklaşık** satırlar dönüştürülür; diğer
her şey atlanır.

| DaVinci Resolve özelliği | Durum | Ne elde edersiniz |
| --- | --- | --- |
| Zaman çizelgesi seçimi | Yaklaşık | Belirlenebildiğinde etkin zaman çizelgesini, aksi halde ilk zaman çizelgesini kullanır. Diğer zaman çizelgelerini içe aktarmak için ayrı `.drt` dosyaları dışa aktarın. |
| Proje adı, kare hızı ve tuval boyutu | Destekleniyor | Zaman çizelgesinden alınır (proje adı bulunamazsa Resolve proje adına geri dönülür). |
| Video ve ses izleri | Destekleniyor | Sırayla içe aktarılır. |
| İz bayrakları (görünürlük, sessize alma, kilit, yönlendirme) | İçe aktarılmaz | Atlanır. |
| Klipler, kesme konumları, boşluklar ve kaynak kırpmaları | Destekleniyor | Zaman çizelgesi başlangıcına göre konumlar, kaynak kırpmaları, akış dizini ve medya kare hızı korunur. |
| Çakışan klipler | Yaklaşık | Bitişik izlere taşınır. |
| Dosya tabanlı medya referansları | Destekleniyor | Yerel yollar çözümlenir ve çevrimdışı dosyalar yeniden bağlama için yollarını korur. Dosya tabanlı kaynağı olmayan klipler atlanır. |
| Bileşik klipler ve iç içe zaman çizelgeleri | Yaklaşık | Katlanmış sekanslara dönüşür. Farklı kare hızına veya tuval boyutuna sahip iç içe zaman çizelgeleri kapsayan projeye uyarlanır; uyarlama sonrasında bir çıktı karesinden kısa kalan klipler atlanır. |
| Yeniden zamanlama ve hız değişiklikleri | İçe aktarılmaz | Atlanır; klipler normal hızda oynatılır. |
| Geçişler ve klip dışı zaman çizelgesi öğeleri | İçe aktarılmaz | Atlanır. |
| Efektler, Fusion başlıkları ve kompozisyonları ile renk derecelendirmeleri | İçe aktarılmaz | Atlanır. |
| Altyazılar | İçe aktarılmaz | Atlanır. |
| Klip işaretçileri | İçe aktarılmaz | Atlanır. |
| Fairlight ses efektleri ve yönlendirmesi | İçe aktarılmaz | Atlanır. |
