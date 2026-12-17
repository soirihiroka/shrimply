# Adobe Premiere Pro

Bir Premiere Pro projesini (`.prproj`) veya eski bir Final Cut Pro 7 XML
dışa aktarımını (`.xml`, `xmeml` kökü) açın. XML için Premiere Pro'da bir sekans
seçin ve **Dosya → Dışa Aktar → Final Cut Pro XML** yolunu izleyin (bkz.
[Adobe'nin XML dışa aktarma kılavuzu](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html)).
DaVinci Resolve dahil diğer düzenleyicilerden alınan eski `xmeml` dışa
aktarımları da aynı dönüştürme kurallarını izler. MKV ve WebM işleme hakkında bilgi
için [İçe Aktar](../import.md#media-handling-on-import) bölümüne bakın.

Aşağıdaki tablodan yalnızca **Destekleniyor** ve **Yaklaşık** satırları
dönüştürülür; diğer her şey atlanır.

| Premiere Pro özelliği | Durum | Sonuç |
| --- | --- | --- |
| Sekans seçimi | Yaklaşık | Yalnızca dosyadaki ilk sekans içe aktarılır. Başka bir sekans seçmek için tek bir sekansı XML olarak dışa aktarın. |
| Proje adı, kare hızı ve tuval boyutu | Destekleniyor | Sekanstan alınır. Boyutlar yoksa Shrimply'nin varsayılan tuval boyutu kullanılır. |
| Video ve ses izleri | Destekleniyor | İz sırası ve etkin/sessiz durumu korunur. |
| Ayrılmış stereo izler (`.xml`) | Destekleniyor | Premiere tarafından dışa aktarılan eşleştirilmiş stereo kanal izleri tek bir izde yeniden birleştirilir. |
| Klipler, kesmeler, boşluklar, kırpmalar ve klip etkinleştirme | Destekleniyor | Dosya destekli video, görüntü ve ses klipleri zaman çizelgesi aralığını, kaynak kırpmalarını, süresini ve etkin/sessiz durumunu korur. |
| Çakışan klipler | Yaklaşık | Bitişik izlere taşınır. |
| Yerel medya yolları | Destekleniyor | Projeden veya XML'den çözümlenir. Yerel `.prproj` ayrıca proje ve medya birlikte taşındığında saklanan göreli yollara da başvurur. Çevrimdışı dosyalar yeniden bağlama için yollarını korur. |
| Sabit ileri oynatma hızı | Yaklaşık | Yerel `.prproj` içinde korunur; `.xml` içinde atlanır. |
| Geçişler | İçe aktarılmaz | Düz kesmelere dönüşür. `.xml`, geçiş hizalamasından geçişlerin etrafındaki kesme konumlarını kurtarır. |
| Ters hız, kare dondurma ve zaman yeniden eşleme | İçe aktarılmaz | Atlanır. |
| Veri izleri ve altyazılar | İçe aktarılmaz | Atlanır. |
| İç içe sekanslar ve çoklu kamera klipleri | İçe aktarılmaz | Atlanır. |
| Oluşturucular, başlıklar ve grafikler | İçe aktarılmaz | Atlanır. |
| Efektler, anahtar kareler, işaretçiler ve mikser yönlendirmesi | İçe aktarılmaz | Atlanır. |
