# Final Cut Pro

Bir Final Cut Pro XML dışa aktarımını (`.fcpxml`) veya paketini (`.fcpxmld`) açın. Dosya
seçici `.fcpxmld` öğesini klasör olarak açarsa içindeki `Info.fcpxml` dosyasını seçin. Final
Cut Pro'da zaman çizelgesini etkinleştirin ve **Dosya → XML Dışa Aktar** seçeneğini seçin. Eski
Final Cut Pro 7 XML (`.xml`, `xmeml` kökü) için
[Adobe Premiere Pro](premiere.md) bölümüne bakın. MKV ve WebM işleme hakkında bilgi için
[İçe Aktar](../import.md#media-handling-on-import) bölümüne bakın.

Yalnızca aşağıdaki **Destekleniyor** ve **Yaklaşık** satırlar dönüştürülür; diğer
her şey atlanır.

| Final Cut Pro özelliği | Durum | Ne elde edersiniz |
| --- | --- | --- |
| Proje seçimi | Yaklaşık | Dışa aktarımdaki yalnızca ilk proje zaman çizelgesi içe aktarılır. Ayrı Shrimply projeleri için her seferinde tek bir proje dışa aktarın. |
| Proje adı, tuval boyutu ve kare hızı | Destekleniyor | Proje adı proje öğesinden alınır (yoksa dosya adına geri dönülür); tuval boyutu ve kare hızı sekans biçiminden (veya önceden tanımlanmış biçim adından) alınır, yoksa Shrimply varsayılanlarına geri dönülür. |
| Hikaye çizgileri, bağlı klipler ve boşluklar | Destekleniyor | Birincil hikaye çizgisi, ikincil hikaye çizgileri, bağlı şeritler ve `tcStart` değerinden sıfırdan başlayan boşluklar. Kare altı düzenlemeler kare ızgarasına oturtulur; bir kareden kısa düzenlemeler atlanır. |
| Video, durağan görüntü ve ses klipleri | Destekleniyor | Dosya tabanlı klipler kırpmaları, bölünmüş ses düzenlemelerini, akış seçimini, etkin durumunu ve video/ses gruplamasını korur. Ses izleri şerit ve role göre ayrılır. |
| Medya referansları ve proxy'ler | Destekleniyor | `file:` URL'lerini ve XML klasörüne göre göreceli yolları çözümler. Özgün medyayı tercih eder ve özgün yol bulunmadığında proxy'lere geri döner. Çevrimdışı yerel dosyalar yeniden bağlama için yollarını korur. |
| Bileşik ve senkronize klipler | Yaklaşık | Zaman çizelgesinde düzenlenebilir kliplere düzleştirilir. Kapsayıcı düzeyindeki görsel ayarlamalar atlanır. |
| Çoklu kamera (Multicam) klipleri | Yaklaşık | Açıkça seçilmiş açılara düzleştirilir. Açık bir açı seçimi olmayan klipler atlanır. |
| Seçmeler (Auditions) | Yaklaşık | Yalnızca etkin klip içe aktarılır. |
| Uzamsal uyarlama ve dönüştürme | Yaklaşık | Medya kliplerinde statik sığdırma, doldurma, yok, ölçek, konum, çapa ve döndürme. Anahtar kareli animasyon statik değerlere indirgenir; kapsayıcılar veya başlıklar üzerindeki ayarlamalar atlanır. |
| Opaklık ve karıştırma modları | Yaklaşık | Medya kliplerindeki statik opaklık korunur; tüm karıştırma modları Normal olur. |
| Klip ses düzeyi ve ses kanalları | Yaklaşık | Statik dB ses düzeyi (kapsayıcı kazancı dahil) aktarılır; tüm kanallar veya roller devre dışı bırakıldığında ses kapatılır. Animasyonlu ses düzeyi statik değerlere indirgenir. |
| Altyazılar ve başlıklar | Yaklaşık | Zamanlama ve düzenlenebilir metin, Shrimply'nin varsayılan biçimlendirmesi kullanılarak aktarılır (altyazılar role göre gruplanır; başlıklar metin klibi olarak aktarılır). Metinsiz başlıklar atlanır. |
| İşaretçiler ve bölüm işaretçileri | Yaklaşık | Metinleri ve süreleriyle (en az bir kare) birlikte yorumlara dönüşür. |
| Geçişler | İçe aktarılmaz | Düz kesmelere dönüşür. |
| Yeniden zamanlama (`timeMap`, `conform-rate`) | İçe aktarılmaz | Atlanır. |
| Efektler, maskeler, renk düzeltmeleri, oluşturucular ve Motion şablonları | İçe aktarılmaz | Atlanır. |
