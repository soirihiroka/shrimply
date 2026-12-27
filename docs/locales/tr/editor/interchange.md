# Zaman Çizelgesi Değişimi

Shrimply, diğer video düzenleyicilerden proje ve zaman çizelgesi dosyalarını
içe aktarır ve medyanızı yeniden çözmeden veya yeniden kodlamadan düzenlenebilir
zaman çizelgelerini dışa aktarır.

- **İçe Aktar**: Masaüstünde **Proje Aç**'ı seçin, başka bir düzenleyiciden
  bir proje veya zaman çizelgesi dosyası seçin ve dönüştürülen `.shrimplydb`
  projesinin nereye kaydedileceğini belirleyin. Devam etmeden önce tüm
  dönüştürme uyarılarını inceleyin ve zaman çizelgesini özgün kurguyla
  karşılaştırın.
- **Dışa Aktar**: Başka bir uygulamada düzenlemeye devam etmek için
  **Dışa Aktar** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) düğmesine tıklayın ve
  **Dışa aktar → Dosya türü** altında bir zaman çizelgesi biçimi seçin. İşlenmiş
  video, ses veya altyazı dosyaları için [Dışa Aktar](export.md) bölümüne bakın.

## Desteklenen düzenleyiciler ve biçimler

Ayrıntılı içe ve dışa aktarma tabloları, kesin dönüştürme kuralları ve
uyarılar için herhangi bir düzenleyici veya biçim sayfasını açın.

| Düzenleyici veya biçim | İçe Aktar | Dışa Aktar |
| --- | --- | --- |
| [Adobe Premiere Pro](interchange/premiere.md) | `.prproj`, FCP7 XML (`.xml`) | FCP7 XML (`.xml`) |
| [Final Cut Pro](interchange/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), FCP7 XML (`.xml`) | `.fcpxml`, FCP7 XML (`.xml`) |
| [DaVinci Resolve](interchange/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` | `.otio`, `.fcpxml`, `.xml`, `.edl` |
| [Kdenlive](interchange/kdenlive.md) | `.kdenlive` | `.kdenlive`, `.otio` |
| [VEGAS Pro](interchange/vegas.md) | `.veg` | Yok |
| [OpenTimelineIO](interchange/otio.md) | `.otio` | `.otio` |
| [CMX 3600 EDL](interchange/edl.md) | Yok | `.edl` |

Dosya seçiciniz bir `.fcpxmld` paketini klasör olarak açıyorsa içindeki
`Info.fcpxml` dosyasını seçin.

## İçe aktarma özellik matrisi

| Özellik | Premiere (`.prproj`) | FCP7 XML (`.xml`) | Final Cut Pro (`.fcpxml`) | Resolve (`.drp` / `.drt`) | VEGAS (`.veg`) | Kdenlive (`.kdenlive`) | OTIO (`.otio`) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| İzler, kesmeler, boşluklar, kırpmalar | Destekleniyor | Destekleniyor | Destekleniyor | Destekleniyor | Destekleniyor | Destekleniyor | Destekleniyor |
| İz / klip etkinleştirme | Destekleniyor | Destekleniyor | Destekleniyor | Yaklaşık | Destekleniyor | Destekleniyor | Destekleniyor |
| Alternatif medya akışları | İçe aktarılmaz | Destekleniyor | Destekleniyor | Destekleniyor | Yaklaşık | Destekleniyor | Yaklaşık |
| Hız, ters oynatma, kare dondurma | Yaklaşık | Yaklaşık | Yaklaşık | İçe aktarılmaz | Yaklaşık | Destekleniyor | Yaklaşık |
| Kesme geçişleri ve kararmalar | Yaklaşık | Yaklaşık | Yaklaşık | Yaklaşık | Yaklaşık | Yaklaşık | Yaklaşık |
| Dönüştürme ve kırpma (anahtar karelerle) | İçe aktarılmaz | Yaklaşık | Yaklaşık | İçe aktarılmaz | İçe aktarılmaz | Yaklaşık | İçe aktarılmaz |
| Opaklık ve karıştırma modları | İçe aktarılmaz | Destekleniyor | Destekleniyor | İçe aktarılmaz | Yaklaşık | Destekleniyor | Yaklaşık |
| Görsel efektler ve renk | İçe aktarılmaz | Yaklaşık | Yaklaşık | İçe aktarılmaz | İçe aktarılmaz | Yaklaşık | İçe aktarılmaz |
| Ses kazancı, pan ve efektler | İçe aktarılmaz | Yaklaşık | Yaklaşık | İçe aktarılmaz | Yaklaşık | Yaklaşık | Yaklaşık |
| Başlıklar ve oluşturucular | İçe aktarılmaz | Yaklaşık | Yaklaşık | İçe aktarılmaz | İçe aktarılmaz | Yaklaşık | İçe aktarılmaz |
| Altyazılar | İçe aktarılmaz | İçe aktarılmaz | Yaklaşık | Yaklaşık | İçe aktarılmaz | Yaklaşık | İçe aktarılmaz |
| İç içe / katlanmış sekanslar | İçe aktarılmaz | Yaklaşık | Yaklaşık | Yaklaşık | İçe aktarılmaz | Yaklaşık | Yaklaşık |
| İşaretçiler ve yorumlar | İçe aktarılmaz | Yaklaşık | Yaklaşık | İçe aktarılmaz | Yaklaşık | Yaklaşık | Yaklaşık |

## Dışa aktarma özellik matrisi

| Özellik | FCP7 XML (`.xml`) | Final Cut Pro (`.fcpxml`) | Kdenlive (`.kdenlive`) | OpenTimelineIO (`.otio`) | CMX 3600 EDL (`.edl`) |
| --- | --- | --- | --- | --- | --- |
| İzler, kesmeler, boşluklar, kırpmalar | Destekleniyor | Destekleniyor | Destekleniyor | Destekleniyor | Yalnızca bir video izi |
| İz / klip etkinleştirme | Destekleniyor | Destekleniyor | Destekleniyor | Destekleniyor | Yalnızca etkin klipler |
| Alternatif medya akışları | Destekleniyor | Destekleniyor | Destekleniyor | Yaklaşık | Dışa aktarılmaz |
| Hız, ters oynatma, kare dondurma | Destekleniyor | Destekleniyor | Destekleniyor | Destekleniyor | İleri hız (`M2`) |
| Değişken hız rampaları | Dışa aktarılmaz | Yaklaşık | Dışa aktarılmaz | Dışa aktarılmaz | Dışa aktarılmaz |
| Kesme geçişleri ve kararmalar | Yaklaşık | Yaklaşık | Yalnızca kenar geçişleri | Yaklaşık | Erimeler (`D`) |
| Dönüştürme ve kırpma (anahtar karelerle) | Yaklaşık | Yaklaşık | Yaklaşık | Dışa aktarılmaz | Dışa aktarılmaz |
| Opaklık ve karıştırma modları | Destekleniyor | Destekleniyor | Destekleniyor | Yaklaşık | Dışa aktarılmaz |
| Görsel efektler ve renk | Yaklaşık | Yaklaşık | Yaklaşık | Dışa aktarılmaz | Dışa aktarılmaz |
| Ses kazancı, pan ve efektler | Yaklaşık | Yaklaşık | Yaklaşık | Yaklaşık | Dışa aktarılmaz |
| Başlıklar ve oluşturucular | Yaklaşık | Yaklaşık | Yaklaşık | Yaklaşık | Dışa aktarılmaz |
| Altyazılar | Dışa aktarılmaz | Yaklaşık | Dışa aktarılmaz | Dışa aktarılmaz | Dışa aktarılmaz |
| İç içe / katlanmış sekanslar | Yaklaşık | Yaklaşık | Yaklaşık | Yaklaşık | Dışa aktarılmaz |
| İşaretçiler ve yorumlar | Yaklaşık | Yaklaşık | Yaklaşık | Yaklaşık | Yaklaşık (`* LOC:`) |
| Kare hızı sınırları | Tam sayı veya NTSC | Herhangi bir rasyonel oran | Herhangi bir rasyonel oran | Herhangi bir rasyonel oran | 23,976, 24, 25, 29,97, 30 fps |

<span id="media-handling-on-import"></span>

## Medya işleme

- **İçe aktarmada**: Referans verilen medyayı kaynak zaman çizelgesinde
  kayıtlı yollarda (veya bir projeyi bilgisayarlar arasında taşırken aynı göreli
  klasörlerde) tutun. Dönüştürülen projeyi kaydetmek, referans verilen her MKV
  veya WebM dosyasındaki akışları yeniden kodlamadan kopyalar. Shrimply tüm
  izleri koruyabildiğinde MP4, VP8 veya Matroska gerektiren diğer akışlar için
  ise MKV kullanır. Aynı kaynağı paylaşan klipler yeni `.shrimplydb` dosyasının
  yanında tek bir kopya kullanır. Eksik medyayı Shrimply içinde yeniden
  bağlayabilirsiniz.
- **Dışa aktarmada**: Dışa aktarılan zaman çizelgeleri doğrudan özgün yerel
  medya dosyalarına bağlanır; bu nedenle kaynak dosyaları dışa aktarılan
  zaman çizelgesiyle birlikte gönderin ve taşırsanız yeniden bağlayın. Bağlı
  veya gömülü medyanın bir zaman çizelgesini dışa aktarmadan önce yerel
  dosyalara yeniden bağlanması gerekir.

İçe aktarılan bir zaman çizelgesini terminalden işlemek için önce düzenleyicide
açın ve `.shrimplydb` olarak kaydedin; bkz. [CLI](cli.md#render-a-project).
