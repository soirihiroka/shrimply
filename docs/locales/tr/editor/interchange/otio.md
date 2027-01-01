# OpenTimelineIO

Shrimply düz `.otio` zaman çizelgelerini (`Timeline.1` / `Stack.1`) içe ve
dışa aktarır. İçe aktarmada, içe aktarma iletişim kutusunda tuval boyutunu ve
kare hızını seçin (en yakın zamanlama için özgün sekans ayarlarıyla eşleştirin).
Medya yolları, MKV ve WebM işleme hakkında bilgi için
[Zaman Çizelgesi Değişimi](../interchange.md#media-handling) bölümüne bakın.

Yalnızca **Desteklenen** ve **Yaklaşık** satırları aktarılır; diğer her şey
atlanır.

| OTIO özelliği | İçe Aktar | Dışa Aktar | Notlar |
| --- | --- | --- | --- |
| Proje adı | Desteklenen | Desteklenen | Zaman çizelgesi adı olarak saklanır (içe aktarma yoksa `.otio` dosya adına geri döner). |
| Tuval boyutu ve kare hızı | İçe aktarılmaz | Yaklaşık | Çekirdek OTIO tuval boyutunu saklamaz; dışa aktarma proje kare hızını `RationalTime.1` değerlerine yazar ve içe aktarma tuval boyutu ile kare hızını seçmenize olanak tanır. |
| Video ve ses izleri | Desteklenen | Desteklenen | İz sırası, etkinleştirme durumu ve Shrimply iz kazancı üst verileri her iki yönde aktarılır. |
| Klipler, devre dışı klipler ve boşluklar (`Clip.1`, `Clip.2`, `Gap.1`, `Filler.1`) | Desteklenen | Desteklenen | Kesmeler, kırpmalar, devre dışı durumu ve boşluklar kayıpsız aktarılır. İçe aktarma çıkış kare ızgarasına oturtur ve bir kareden kısa klipleri atlar. |
| Kaynak kırpmaları ve medya zaman kodu | Desteklenen | Desteklenen | `source_range` ve `available_range` değerlerini kullanır. |
| Yerel medya (`ExternalReference.1`) | Desteklenen | Desteklenen | Mutlak yolları, göreceli yolları ve `file:` URL'lerini destekler. Çevrimdışı yerel dosyalar içe aktarmada yeniden bağlama için yollarını korur. |
| İç içe yığınlar ve izler | Yaklaşık | Yaklaşık | Katlanmış sekanslar kırpmaları uygulanmış iç içe `Stack.1` düğümleri olarak aktarılır. |
| Geçişler (`Transition.1`) | Yaklaşık | Yaklaşık | Erimeler (`SMPTE_Dissolve`), adlandırılmış geçişler (`Custom_Transition`) ve kenar geçişleri birbirine değen klipler veya klip kenarları arasında aktarılır. |
| Sabit hız, ters oynatma ve dondurma (`LinearTimeWarp.1`, `FreezeFrame.1`) | Yaklaşık | Desteklenen | Sabit hız, ters oynatma ve kare dondurmalar standart OTIO zaman efektleri aracılığıyla aktarılır. |
| Oluşturucular (`GeneratorReference.1`) | Yaklaşık | Yaklaşık | Düz renk (`kdenlive:SolidColor`), SMPTE çubukları (`SMPTEBars`), beyaz gürültü (`WhiteNoise`) ve Shrimply metni (`shrimply:Text`) her iki yönde aktarılır. |
| Klip ve zaman çizelgesi işaretçileri (`Marker.2`) | Yaklaşık | Yaklaşık | Klip işaretçileri kliplere eklenir; zaman çizelgesi yorumları renk adlarıyla yığın düzeyinde işaretçiler olarak aktarılır. |
| Shrimply klip üst verileri | Yaklaşık | Yaklaşık | Statik opaklık, karıştırma modu, kazanç, pan ve akış dizini `metadata.shrimply` üzerinden gidiş-dönüş yapar. |
| Dönüştürme, kırpma, anahtar kareler, görsel/ses efektleri ve altyazılar | İçe aktarılmaz | Dışa aktarılmaz | Atlanır; efektler ve anahtar kareler için [Final Cut Pro XML](final-cut-pro.md), [Kdenlive](kdenlive.md) veya [FCP7 XML](premiere.md) kullanın. |
| OTIO paketleri (`.otioz`, `.otiod`) | İçe aktarılmaz | Dışa aktarılmaz | Yalnızca ayrı yerel medyalı düz `.otio` dosyaları. |
