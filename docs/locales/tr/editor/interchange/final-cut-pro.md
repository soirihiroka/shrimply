# Final Cut Pro

Shrimply, Final Cut Pro XML (`.fcpxml`) dosyalarını içe ve dışa aktarır ve
ayrıca `.fcpxmld` paketlerini açar (dosya seçiciniz paketi klasör olarak
açarsa içindeki `Info.fcpxml` dosyasını seçin). Final Cut Pro'da zaman
çizelgesini etkinleştirin ve **Dosya → XML Dışa Aktar** seçeneğini seçin. Eski
Final Cut Pro 7 XML (`.xml`, `xmeml` kökü) için [Adobe Premiere Pro](premiere.md)
bölümüne bakın. Medya yolları, MKV ve WebM işleme hakkında bilgi için
[Zaman Çizelgesi Değişimi](../interchange.md#media-handling) bölümüne bakın.

Yalnızca **Destekleniyor** ve **Yaklaşık** satırları aktarılır; diğer her şey
atlanır.

| Final Cut Pro özelliği | İçe Aktar | Dışa Aktar | Notlar |
| --- | --- | --- | --- |
| Proje seçimi | Yaklaşık | Destekleniyor | İçe aktarma ilk proje zaman çizelgesini okur; dışa aktarma etkin Shrimply zaman çizelgesini yazar. |
| Proje adı, tuval boyutu ve kare hızı | Destekleniyor | Destekleniyor | Her iki yönde de herhangi bir rasyonel kare hızı desteklenir. |
| Hikaye çizgileri, bağlı klipler, şeritler ve boşluklar | Destekleniyor | Destekleniyor | Birincil/ikincil hikaye çizgileri, bağlı şeritler ve boşluklar kare ızgarasına hizalanır. |
| Video, durağan görüntü ve ses klipleri | Destekleniyor | Destekleniyor | Dosya tabanlı klipler kırpmaları, bölünmüş düzenlemeleri, akış seçimini (`srcID`), etkin durumunu ve yerel medya yollarını korur. İçe aktarmada özgün medya yoksa yedek olarak proxy'ler kullanılır. |
| Bileşik, senkronize, çoklu kamera (multicam) ve seçme (audition) klipleri | Yaklaşık | Yaklaşık | İçe aktarmada bileşik/senkronize klipler düzleştirilir, multicam klipler seçili açıyı, seçmeler ise etkin klibi kullanır. Dışa aktarmada katlanmış sekanslar `<media>` bileşik `<ref-clip>` öğelerine dönüşür. |
| Uzamsal uyarlama, dönüştürme ve kırpma | Yaklaşık | Yaklaşık | Ölçek, konum, çapa, döndürme ve kırpma/kesme (`adjust-crop`) her iki yönde de `<keyframeAnimation>` eğrileriyle aktarılır. |
| Opaklık ve karıştırma modları | Destekleniyor | Destekleniyor | Statik ve anahtar kareli opaklık (`adjust-blend`) ile tüm standart karıştırma modları her iki yönde aktarılır. |
| Yeniden zamanlama (`timeMap`, `conform-rate`) | Yaklaşık | Yaklaşık | Sabit hız, ters oynatma ve kare dondurma yerel olarak aktarılır; değişken hız rampaları içe aktarmada kademeli hız anahtar karelerine, dışa aktarmada örneklenmiş `<timeMap>` noktalarına dönüştürülür. |
| Geçişler (`<transition>`) | Yaklaşık | Yaklaşık | Kesme geçişleri ve video kenar geçişleri hikaye çizgilerinde (`<spine>`) aktarılır; tanınan geçiş türleri ada göre eşlenir. |
| Ses düzeyi, geçişler ve pan | Yaklaşık | Yaklaşık | Statik ve anahtar kareli dB ses düzeyi (`adjust-volume`), `fadeIn`/`fadeOut` ve statik/anahtar kareli `adjust-panner` her iki yönde aktarılır. |
| Yaygın video ve ses filtreleri | Yaklaşık | Yaklaşık | Tanınan değiştiriciler (bulanıklık, keskinleştirme, vinyet, ters çevirme, parıltı, renk/parlaklık anahtarlama, renk ayarları/derecelendirme, LUT, yansıtma, pikselleştirme, posterleştirme, eşik, kabartma, kenar algılama, mercek bozulması, film greni, alt gölge, EQ, alçak/yüksek geçiren filtre, perde, kompresör, sınırlayıcı, gürültü kapısı, eko, koro, tremolo, yankı, bozulma, loudness) anahtar kareli parametrelerle `<filter-video>` / `<filter-audio>` efektleri olarak aktarılır. Tanınmayan efektler ve Motion şablonları atlanır. |
| Düz renk, çubuklar ve gürültü oluşturucuları | Yaklaşık | Yaklaşık | Düz Renk, SMPTE Renk Çubukları / Test Deseni ve Beyaz Gürültü `<video>` oluşturucu klipleri olarak aktarılır. |
| Başlıklar | Yaklaşık | Yaklaşık | Düzenlenebilir metin, yazı tipi ailesi, boyut, renk, kalın/italik, hizalama ve görsel ayarlamalar `<title>` üzerinden aktarılır. |
| Altyazılar | Yaklaşık | Yaklaşık | Altyazı izleri zamanlama, metin ve dil rolüyle `<caption>` öğeleri olarak aktarılır. |
| İşaretçiler ve bölüm işaretçileri | Yaklaşık | Yaklaşık | Klip işaretçileri kliplere eklenir; zaman çizelgesi yorumları ana eksen (spine) `<marker>` öğeleri olarak aktarılır. |
