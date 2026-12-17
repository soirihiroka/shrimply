# İçe Aktar

Masaüstünde **Proje Aç**'ı seçin, başka bir video düzenleyiciden bir proje veya
zaman çizelgesi dosyası seçin ve dönüştürülen `.shrimp` projesinin nereye
kaydedileceğini belirleyin. Devam etmeden önce tüm dönüştürme uyarılarını
inceleyin ve zaman çizelgesini özgün kurguyla karşılaştırın.

## Desteklenen proje ve zaman çizelgesi biçimleri

| Düzenleyici veya biçim | Kabul edilen dosyalar |
| --- | --- |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| [VEGAS Pro](import/vegas.md) | `.veg` |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |

Dosya seçiciniz bir `.fcpxmld` paketini klasör olarak açıyorsa içindeki
`Info.fcpxml` dosyasını seçin.

## İçe aktarımda medya işleme

Referans verilen medyayı kaynak zaman çizelgesinde kayıtlı yollarda (veya bir
projeyi bilgisayarlar arasında taşırken aynı göreli klasörlerde) tutun.
Dönüştürülen projeyi kaydetmek, referans verilen MKV ve WebM kaynaklarını yeni
`.shrimp` dosyasının yanına kayıpsız olarak MP4 biçiminde yeniden çoklar ve aynı
kaynağa başvuran klipler tek bir MP4 dosyasını paylaşır. Dönüştürmeden önce
eksik MKV veya WebM dosyalarını özgün düzenleyicide yeniden bağlayın; diğer
çevrimdışı dosyalar Shrimply'de yeniden bağlayabilmeniz için kayıtlı yollarını
korur.

İçe aktarılan bir zaman çizelgesini terminalden işlemek için önce düzenleyicide
açın ve `.shrimp` olarak kaydedin; bkz. [CLI](cli.md#render-a-project).
