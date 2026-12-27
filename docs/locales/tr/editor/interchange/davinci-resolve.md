# DaVinci Resolve

Shrimply yerel DaVinci Resolve projelerini (Proje Yöneticisi'nden dışa
aktarılan `.drp`) ve zaman çizelgelerini (seçili zaman çizelgesinden dışa
aktarılan `.drt`) içe aktarır. Daha kapsamlı efekt, işaretçi ve hız uyumluluğu
için — veya kurguları DaVinci Resolve'a geri aktarmak üzere —
[OpenTimelineIO](otio.md) (`.otio`),
[Final Cut Pro XML](final-cut-pro.md) (`.fcpxml`),
[Final Cut Pro 7 XML](premiere.md) (`.xml`) veya
[CMX 3600 EDL](edl.md) (`.edl`) kullanın. Medya yolları, MKV ve WebM işleme
hakkında bilgi için [Zaman Çizelgesi Değişimi](../interchange.md#media-handling)
bölümüne bakın.

## İçe Aktar (`.drp` / `.drt`)

Yalnızca aşağıdaki **Destekleniyor** ve **Yaklaşık** satırlar dönüştürülür; diğer
her şey atlanır.

| DaVinci Resolve özelliği | Durum | Ne elde edersiniz |
| --- | --- | --- |
| Zaman çizelgesi seçimi | Yaklaşık | Belirlenebildiğinde etkin zaman çizelgesini, aksi halde ilk zaman çizelgesini kullanır. Diğer zaman çizelgelerini içe aktarmak için ayrı `.drt` dosyaları dışa aktarın. |
| Proje adı, kare hızı ve tuval boyutu | Destekleniyor | Zaman çizelgesinden alınır (proje adı bulunamazsa Resolve proje adına geri dönülür). |
| Video ve ses izleri | Destekleniyor | Sırayla içe aktarılır. |
| İz bayrakları (görünürlük, sessize alma, kilit, yönlendirme) | İçe aktarılmaz | Atlanır. |
| Klipler, kesme konumları, boşluklar, kırpmalar ve klip etkinleştirme | Destekleniyor | Zaman çizelgesi başlangıcına göre konumlar, kaynak kırpmaları, akış dizini, medya kare hızı ve klip etkin durumu korunur. |
| Çakışan klipler | Yaklaşık | Bitişik izlere taşınır. |
| Dosya tabanlı medya referansları | Destekleniyor | Yerel yollar çözümlenir ve çevrimdışı dosyalar yeniden bağlama için yollarını korur. Dosya tabanlı kaynağı olmayan klipler atlanır. |
| Bileşik klipler ve iç içe zaman çizelgeleri | Yaklaşık | Katlanmış sekanslara dönüşür. Farklı kare hızına veya tuval boyutuna sahip iç içe zaman çizelgeleri kapsayan projeye uyarlanır; uyarlama sonrasında bir çıktı karesinden kısa kalan klipler atlanır. |
| Geçişler (`Sm2TiTransition`) | Yaklaşık | Birbirine değen klipler arasındaki video ve ses geçişleri eşleşen Shrimply kesme geçişlerine dönüşür; kenar geçişleri giriş veya çıkış geçişlerine (fade) dönüşür. |
| Altyazılar (`SubtitleTrackVec`) | Yaklaşık | Düz metin altyazı öğeleri varsayılan stille Shrimply altyazıları olarak içe aktarılır; okunamayan altyazı öğeleri atlanır. |
| Yeniden zamanlama ve hız değişiklikleri | İçe aktarılmaz | Atlanır; klipler normal hızda oynatılır. Hız değişikliklerini aktarmak için Resolve'dan `.otio` veya `.fcpxml` dışa aktarın. |
| Efektler, Fusion başlıkları ve kompozisyonları ile renk derecelendirmeleri | İçe aktarılmaz | Atlanır. |
| Klip işaretçileri | İçe aktarılmaz | Atlanır. İşaretçileri aktarmak için Resolve'dan `.otio`, `.fcpxml` veya `.xml` dışa aktarın. |
| Fairlight ses efektleri ve yönlendirmesi | İçe aktarılmaz | Atlanır. |

## DaVinci Resolve'a Dışa Aktar

Shrimply yerel `.drp` veya `.drt` veritabanları yazmaz. Bir Shrimply zaman
çizelgesini DaVinci Resolve'a göndermek için **Dışa aktar → Dosya türü**
altından Resolve'un desteklediği değişim biçimlerinden birini dışa aktarın:

- **[Final Cut Pro XML](final-cut-pro.md)** (`.fcpxml`) — Anahtar kareler,
  dönüştürme, kırpma, karıştırma modları, yeniden zamanlama, başlıklar,
  altyazılar ve yaygın efektler için en iyi genel doğruluk.
- **[Final Cut Pro 7 XML](premiere.md)** (`.xml`) — Bağlı A/V grupları ve
  anahtar kareler içeren tam sayı veya NTSC zaman çizelgeleri için iyi bir
  alternatif.
- **[OpenTimelineIO](otio.md)** (`.otio`) — Temiz kurgu yapısı, katlanmış
  sekanslar, sabit hız ve işaretçiler.
- **[CMX 3600 EDL](edl.md)** (`.edl`) — Geleneksel uyarlama (conform) iş
  akışları için tek izli kesmeler, erimeler ve işaretçiler.
