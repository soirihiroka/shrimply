# İçe Aktar

Masaüstünde **Proje Aç**'ı seçip bir proje veya zaman çizelgesi dosyası
seçin, ardından dönüştürülen `.shrimp` projesinin nereye kaydedileceğini
belirleyin. Devam etmeden önce içe aktarma uyarılarını kontrol edin ve
dönüştürülen kurguyu orijinaliyle karşılaştırın.

## Desteklenen proje biçimleri

| Düzenleyici veya biçim | Dosyalar |
| --- | --- |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| Sony / MAGIX VEGAS Pro | `.veg` |

Dosya seçici `.fcpxmld` paketini bir klasör olarak gösteriyorsa içindeki
`Info.fcpxml` dosyasını açın.

## İçe aktarımda medya işleme

Referans verilen medyayı kaynak zaman çizelgesindeki yollarda erişilebilir
tutun. İçe aktarılan projeyi kaydetmek, yeniden çoklanan MKV ve WebM
medyasını yeni `.shrimp` dosyasının yanına MP4 olarak yazar. Aynı kaynağı
paylaşan klipler tek bir MP4 paylaşır. Eksik MKV veya WebM dosyalarını içe
aktarmadan önce yeniden bağlayın. Diğer eksik dosyalar Shrimply'de yeniden
bağlanmak üzere bağlı kalır.

İçe aktarılan bir zaman çizelgesini terminalden işlemek için önce
düzenleyicide açın ve `.shrimp` olarak kaydedin. Bkz.
[CLI](cli.md#render-a-project).

## VEGAS Pro

Medyanın göreli yollarını koruyarak özgün `.veg` dosyasını açın. Shrimply izleri, kesimleri, kırpma noktalarını ve grupları içe aktarır. İşaretçiler yoruma dönüşür. Hızı ve geçişleri kontrol edin. Korumak istediğiniz başlıkları, oluşturulan medyayı, iç içe projeleri ve efektleri içe aktarmadan önce VEGAS’ta işleyin.
