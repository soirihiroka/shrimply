# OpenTimelineIO

Düz bir `.otio` zaman çizelgesi (`Timeline.1` / `Stack.1`) açın ve içe aktarma
iletişim kutusunda tuval boyutunu ve kare hızını seçin. En yakın zamanlama
için özgün sekans ayarlarıyla eşleştirin. MKV ve WebM işleme hakkında bilgi için
[İçe Aktar](../import.md#media-handling-on-import) sayfasına bakın.

Yalnızca aşağıdaki **Desteklenen** ve **Yaklaşık** satırları dönüştürülür;
diğer her şey atlanır.

| OTIO özelliği | Durum | Ne elde edersiniz |
| --- | --- | --- |
| Proje adı | Desteklenen | Zaman çizelgesi adından alınır; yoksa `.otio` dosya adına geri döner. |
| Tuval boyutu ve kare hızı | İçe aktarılmaz | İçe aktarma iletişim kutusunda seçilir (çekirdek OTIO şeması bunları saklamaz). |
| Video ve ses izleri | Desteklenen | İz sırası ve etkinleştirme durumu korunur. Desteklenmeyen iz türleri atlanır. |
| Klipler ve boşluklar (`Clip.1`, `Clip.2`, `Gap.1`, `Filler.1`) | Desteklenen | Kesim konumları kaynak sürelerini biriktirir ve çıkış kare ızgarasına yuvarlar. Bir kareden kısa klipler atlanır; sondaki bir boşluk zaman çizelgesini uzatmayabilir. |
| Kaynak kırpmaları ve medya zaman kodu | Desteklenen | `source_range` değerini veya belirtilmemişse `available_range` değerini kullanır ve `available_range` başlangıç zaman kodunu çıkarır. |
| Yerel medya (`ExternalReference.1`) | Desteklenen | Mutlak yolları, `.otio` dosyasına göre göreceli yolları ve `file:` URL'lerini destekler. Birden fazla varsa etkin medya başvurusunu kullanır. Çevrimdışı yerel dosyalar yeniden bağlama için yollarını korur. |
| İç içe yığınlar ve izler | Yaklaşık | Kırpmaları uygulanmış, düzenlenebilir katlanmış sekanslara dönüşür. Yalnızca üst izle eşleşen medya türünü oynatır. |
| SMPTE erimeleri (`Transition.1`) | Yaklaşık | Bitişik klipler arasında ortalanmış çapraz geçişlere veya klip kenarlarında giriş/çıkış geçişlerine dönüşür. Asimetrik kaydırmalar yaklaşık olarak hesaplanır ve süreler bitişik kliplere göre kırpılabilir. |
| Sabit hızlı oynatma (`LinearTimeWarp.1`) | Yaklaşık | Dosya destekli kliplerdeki etkin, sıfırdan farklı doğrusal zaman bükümleri, düzenleme uzunluğunu korurken oynatma hızını değiştirir. Bir klipte birden fazla varsa yalnızca sonuncusu uygulanır. |
| Kdenlive düz renk (`GeneratorReference.1`) | Desteklenen | Bir video izindeki `kdenlive:SolidColor`, Shrimply düz arka planına dönüşür. |
| Devre dışı klipler | İçe aktarılmaz | Boşluk olarak korunur. |
| Eksik medya, uzak URL'ler, görüntü dizileri ve diğer oluşturucular | İçe aktarılmaz | Boşluk olarak korunur. |
| Kare dondurma (sıfır hız), hız rampaları ve diğer efektler | İçe aktarılmaz | Atlanır. |
| Erime olmayan geçişler | İçe aktarılmaz | Düz kesimlere dönüşür. |
| İşaretçiler ve zaman çizelgesi başlangıç zaman kodu | İçe aktarılmaz | Atlanır. |
| OTIO paketleri (`.otioz`, `.otiod`) | İçe aktarılmaz | Kabul edilmez; ayrı medya dosyalarıyla düz bir `.otio` zaman çizelgesi dışa aktarın. |
