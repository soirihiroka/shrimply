# Adobe Premiere Pro

Shrimply yerel Premiere Pro projelerini (`.prproj`) ve eski Final Cut Pro 7
XML dosyalarını (`.xml`, `xmeml` kökü) içe aktarır ve Premiere Pro için FCP7 XML
(`.xml`) dışa aktarır. Premiere Pro'da bir sekansı dışa aktarmak için
**Dosya → Dışa Aktar → Final Cut Pro XML** yolunu izleyin (bkz.
[Adobe'nin XML dışa aktarma kılavuzu](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html)).
DaVinci Resolve dahil diğer düzenleyicilerden alınan eski `xmeml` dosyaları da
aynı kuralları izler. Medya yolları, MKV ve WebM işleme hakkında bilgi için
[Zaman Çizelgesi Değişimi](../interchange.md#media-handling) bölümüne bakın.

## İçe Aktar

Aşağıdaki tablodan yalnızca **Destekleniyor** ve **Yaklaşık** satırları
dönüştürülür; diğer her şey atlanır.

| Premiere Pro özelliği | Durum | Sonuç |
| --- | --- | --- |
| Sekans seçimi | Yaklaşık | Yalnızca dosyadaki ilk sekans içe aktarılır. Başka bir sekans seçmek için tek bir sekansı XML olarak dışa aktarın. |
| Proje adı, kare hızı ve tuval boyutu | Destekleniyor | Sekanstan alınır. Boyutlar yoksa Shrimply'nin varsayılan tuval boyutu kullanılır. |
| Video ve ses izleri | Destekleniyor | İz sırası ve etkin/sessiz durumu korunur. |
| Ayrılmış stereo izler (`.xml`) | Destekleniyor | Premiere tarafından dışa aktarılan eşleştirilmiş stereo kanal izleri tek bir izde yeniden birleştirilir. |
| Klipler, kesmeler, boşluklar, kırpmalar, akış dizini ve klip etkinleştirme | Destekleniyor | Dosya destekli video, görüntü ve ses klipleri zaman çizelgesi aralığını, kaynak kırpmalarını, süresini, akış dizinini (`.xml`), bağlı A/V gruplarını (`.xml`) ve etkin/sessiz durumunu korur. |
| Çakışan klipler | Yaklaşık | Bitişik izlere taşınır. |
| Yerel medya yolları | Destekleniyor | Projeden veya XML'den çözümlenir. Yerel `.prproj` ayrıca proje ve medya birlikte taşındığında saklanan göreli yollara da başvurur. Çevrimdışı dosyalar yeniden bağlama için yollarını korur. |
| Sabit hız, ters oynatma ve kare dondurma | Yaklaşık | İleri hız, ters oynatma ve kare dondurma hem `.prproj` hem de `.xml` (`Time Remap`) içinde içe aktarılır. Değişken hız rampaları atlanır. |
| Geçişler | Yaklaşık | Kesme geçişleri (Cross Fade, Fade Through Color, Wipe, Iris, Clock Wipe, Slide, Push, Zoom, Spin, Flip, ses çapraz geçişleri) ve kenar geçişleri hem `.prproj` hem de `.xml` içinde yaklaştırılır. |
| Dönüştürme, kırpma, opaklık ve karıştırma modları (`.xml`) | Yaklaşık | Basic Motion (konum, ölçek, döndürme, çapa), Crop, Opaklık (anahtar kareler dahil) ve `<compositeMode>` karıştırma modları `.xml` dosyasından içe aktarılır. `.prproj` içinde atlanır. |
| Ses seviyeleri, pan ve yaygın filtreler (`.xml`) | Yaklaşık | Ses Seviyeleri, Ses Panı (anahtar kareler dahil) ve tanınan video/ses filtreleri `.xml` dosyasından yaklaştırılır. `.prproj` içinde atlanır. |
| İç içe sekanslar, renk matları, çubuklar ve metin başlıkları (`.xml`) | Yaklaşık | İç içe `<sequence>` öğeleri katlanmış sekanslara dönüşür; Color Matte, Bars ve Text oluşturucuları `.xml` içinde arka planlara veya düzenlenebilir metin kliplerine dönüşür. `.prproj` içinde atlanır. |
| Sekans ve klip işaretçileri (`.xml`) | Yaklaşık | Sekans işaretçileri renk eşleşmeli yorumlara dönüşür; klip işaretçileri `.xml` içinde kliplere eklenir. `.prproj` içinde atlanır. |
| Çoklu kamera klipleri, veri izleri, altyazılar ve mikser yönlendirmesi | İçe aktarılmaz | Atlanır. |

## Dışa Aktar

**Dışa aktar → Dosya türü** altında **Final Cut Pro 7 XML (`.xml`)** seçeneğini
seçin. Tam sayı veya NTSC kare hızı gerektirir.

| Shrimply özelliği | Durum | Premiere Pro ne elde eder |
| --- | --- | --- |
| Sekans ayarları, izler, kesmeler, kırpmalar ve akış dizini | Destekleniyor | Tuval boyutu, kare hızı, video/ses izleri, iz ve klip etkinleştirme, bağlı A/V grupları (`<link>`) ve `<sourcetrack>` akış dizini. |
| Sabit hız, ters oynatma ve kare dondurma | Destekleniyor | `Time Remap` (`speed` yüzdesi ve `reverse` bayrağı) olarak dışa aktarılır. Değişken hız rampaları atlanır. |
| Kesme geçişleri ve kenar geçişleri | Yaklaşık | Birbirine değen klipler arasındaki kesme geçişleri ve klip giriş/çıkış geçişleri `<transitionitem>` öğeleri olarak dışa aktarılır. |
| Dönüştürme, kırpma, opaklık ve karıştırma modları | Yaklaşık | Basic Motion (ölçek, döndürme, merkez, dayanak noktası), Crop ve Opaklık anahtar karelerle dışa aktarılır; karıştırma modları `<compositeMode>` aracılığıyla dışa aktarılır. |
| Görsel ve ses değiştiricileri | Yaklaşık | Tanınan video değiştiricileri (bulanıklık, keskinleştirme, vinyet, ters çevirme, parıltı, renk/parlaklık anahtarlama, renk düzeltme/derecelendirme, LUT, yansıtma, pikselleştirme, posterleştirme, eşik, kabartma, kenar algılama, mercek bozulması, film greni, alt gölge) ve ses değiştiricileri (alçak/yüksek geçiren filtre, perde, EQ, kompresör, sınırlayıcı, gürültü kapısı, eko, koro, tremolo, yankı, bozulma, loudness) anahtar kareli parametrelerle `<filter>` düğümleri olarak dışa aktarılır. |
| Ses kazancı ve pan | Yaklaşık | Birleştirilmiş klip ve iz kazancı Audio Levels olarak (anahtar karelerle) dışa aktarılır; pan Audio Pan olarak (anahtar karelerle) dışa aktarılır. |
| Oluşturucular ve metin klipleri | Yaklaşık | Düz Renk, Test Deseni, Beyaz Gürültü ve Metin klipleri `<generatoritem>` öğeleri olarak dışa aktarılır. |
| Katlanmış sekanslar | Yaklaşık | `<clipitem>` içinde iç içe `<sequence>` öğeleri olarak dışa aktarılır. |
| Zaman çizelgesi yorumları ve klip işaretçileri | Yaklaşık | Renk eşleşmeli sekans ve klip `<marker>` öğeleri olarak dışa aktarılır. |
| Altyazılar ve efekt maskeleri | Dışa aktarılmaz | Atlanır; altyazıları [Dışa Aktar](../export.md#captions-and-plain-text) üzerinden ayrı dışa aktarın. |
