# Düzenleme

Bir proje oluşturun, tuval boyutunu ve kare hızını ayarlayın, ardından zaman
çizelgesine medya ekleyin.

## Çalışma Alanı

**Önizleme** düzenlemeyi gösterir. **Zaman çizelgesi** klipleri düzenler.
Ayarlarını **denetçi** içinde değiştirmek için bir klip seçin.

## İzler

| İz | İçerik |
| --- | --- |
| Video | Görüntü kayıtları, resimler, metin ve üretilen görseller. Üstteki izler alttakilerin üzerine çizilir. |
| Ses | Sesler, kayıtlar ve üretilen konuşmalar. |
| Altyazılar | İşleyebileceğiniz veya [ayrı olarak dışa aktarabileceğiniz](#captions-and-plain-text) zamanlamalı altyazılar. |
| Yorumlar | Önizleme ve dışa aktarımın dışında bırakılan zaman çizelgesi notları. |

## Zaman çizelgesi düzenleme

- Taşımak için bir klibi sürükleyin. Kırpmak için bir kenarını sürükleyin.
- Oynatma kafasında bölmek için <kbd>S</kbd> tuşuna veya dalgalı kırpma için <kbd>Q</kbd> tuşuna basın.
- İlgili klipleri birlikte taşımak için **Grupla**'yı veya zaman çizelgesinde
  iç içe yerleştirmek için **Sekansı Katla**'yı kullanın.

## Medya ve desteklenen biçimler

Oynatma kafasını istediğiniz başlangıç zamanına getirin, hedef izi seçin ve
o izin denetimlerinde
<img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="Ekle"> **Ekle**
düğmesine tıklayarak
<img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/document-open-symbolic.svg" alt="İçe Aktar"> **Medya İçe Aktar…**
veya **Altyazı İçe Aktar…** seçeneğini belirleyin ya da dosyaları doğrudan
zaman çizelgesine sürükleyin. O türden birden fazla iz seçiliyse dosya hepsine
eklenir.

Video ve ses dosyaları yalnızca video veya ses izlerine içe aktarılabilir.
WebVTT dosyaları yalnızca altyazı izlerine içe aktarılabilir. MKV ve WebM
içe aktarımları, kaynak dosyanın dizininde MP4'e kayıpsız olarak yeniden
çoklamadan önce onay ister. Mevcut bir MP4 dosyasının üzerine hiçbir zaman
yazılmaz. Zaman çizelgesi yeni MP4'ü kullanır ve başarılı bir içe aktarımın
ardından açılan iletişim kutusu orijinali tutma veya silme seçeneği sunar
(varsayılan olarak tutulur; iptal edilmesi veya başarısız olması durumunda
hiçbir zaman silinmez).

### Desteklenen biçimler

| Tür | Biçimler |
| --- | --- |
| Zaman çizelgesi video kapsayıcıları | MP4 ve MOV |
| Yeniden çoklama gerektiren video girdileri | MKV ve WebM. Shrimply sıkıştırılmış akışları bir MP4 dosyasına kopyalar ve bu dosyayı ekler. Uyumsuz kodekler, ekler veya VP9 WebM şeffaflığı gibi ek paket verileri için içe aktarım başarısız olur. |
| Video kodekleri | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 ve etkin GPU arka ucunun FFmpeg donanım kod çözücüsü tarafından desteklenen diğer kodekler |
| Kamera RAW (isteğe bağlı eklenti) | [Özgür Olmayan Kodekler](integrations/nonfree-codecs.md) aracılığıyla Blackmagic RAW (`.braw`) ve RED (`.r3d`) |
| Görseller ve belgeler | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG ve PDF |
| Ses | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus ve WAV |
| Altyazılar | WebVTT |
| Katmanlı görseller | PSD ve Krita |
| 3B içerik | OBJ, GLB ve PLY |
| Harici ve yordamsal sahneler | [Blender](integrations/blender.md), [Manim](integrations/manim.md) ve [Ebi](#ebi-clips) |

Video oynatma ve kod çözme için desteklenen bir GPU gerekir. Bkz.
[platform gereksinimleri](install.md). Diğer düzenleyicilerden mevcut zaman
çizelgelerini dönüştürmek için [İçe Aktar](import.md) sayfasına bakın.

### Ebi klipleri

Bir `.ebi` dosyasını video izine sürükleyin (eski `.sanim` uzantısı da kabul
edilir). Betiği, içe aktarılan bir modülü veya bir veri dosyasını kaydetmek
klibi yeniler. Animasyon uzarsa klibi uzatın.
[`reflect(...)`](../ebi/variables.md#reflected-inputs) ile dışa açılan
değerler denetçide görünür.

CLI'da yansıtılan parametreleri incelemek veya değiştirmek için
`shrimply ebi get --help` ve `shrimply ebi set --help` komutlarını kullanın.

### Medya oluşturma ve kaydetme

- **Medya oluştur:** Bir izdeki boş bir noktada **Ekle**'yi kullanın. Yeni
  öğeler bir sonraki klipten önce durur. Konuşma sentezi ve video üretimi bir
  [hesaplama sunucusu](../compute-server/install.md) gerektirir.
- **Ekran Kaydı:** Video izinde sistem yakalama seçicisini açar ve o izdeki
  bir sonraki klipten önce durur.
- **Mikrofon:** Ses izinde varsayılan girişten kayıt yapar.

Kayıt sırasında oynatma ilerler ve kaydedilen klip orijinal oynatma kafası
konumunda başlar.

## Değiştiriciler, anahtar kareler ve geçişler

Değiştiriciler yukarıdan aşağıya doğru çalışır. Kullanılabilir değiştiricilerini
denetçide görmek için bir klip seçin. Kopyalanan bir yığını başka bir klipte
yeniden kullanmak için **Değiştiricileri Yapıştır**'ı kullanın.

- **Anahtar kareler ve animasyon:** Oynatma kafasında bir anahtar kare ekleyin,
  ardından zamanlamayı ve yumuşatmayı ayarlamak için anahtar kare grafiğini
  kullanın. Yordamsal animasyon için
  [özellik ifadelerini](../ebi/expressions.md) kullanın.
- **Oynatma:** Görsel bir klibin ve anahtar kareli özelliklerinin ne sıklıkta
  güncelleneceğini sınırlamak için **Seçenekler → Oynatma → Kare hızı**
  yolunu kullanın. Kaynağın olağan temposu için **Yerel**'i seçin. Sınır,
  önizlemede ve dışa aktarımda geçerlidir; anahtar kare grafiği zaman çizelgesi
  zamanlamasını korur. Oynatma paneli ayrıca desteklenen yerlerde hız ve
  tekrar seçenekleri sunar.
- **Video değiştiricileri:** Vektör değiştiricileri yollar üzerinde, raster
  değiştiricileri ise pikseller üzerinde çalışır. İkisi arasında dönüşüm yapan
  bir değiştirici, kendisinden sonra hangi değiştiricilerin gelebileceğini
  değiştirir.
- **Geçişler:** Bir giriş veya çıkış solması eklemek için bir video ya da ses
  klibinin **sol üst** veya **sağ üst** köşesinden içeriye doğru sürükleyin
  ve boyutlandırmak için iç tutamacı sürükleyin. Klipler arasına bir geçiş
  eklemek için aynı izde iki klibin birleştiği **kesmenin üst kısmına**
  tıklayın (önce ayrı kenar solmalarını temizleyin), boyutlandırmak için her
  iki dış tutamacı sürükleyin veya ayarları denetçide düzenlemek için
  üzerine tıklayın.

## Dışa Aktar

<span id="export-types"></span>

### Video ve animasyon

| Video kodeki | Dosya türleri | Donanım kodlayıcıları | Şeffaflık |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux ve Windows), VA-API (Linux'ta AMD ve Intel), VideoToolbox (macOS), MediaCodec (Android) | Hayır |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux ve Windows) | Hayır |
| VP8 | MKV, WebM, AVI | Yalnızca CPU | MKV ve WebM |
| VP9 | MP4, MKV, WebM, AVI | Yalnızca CPU | MKV ve WebM |
| ProRes | MOV, MKV, AVI | Yalnızca CPU | 4444 ve 4444 XQ profilleri |
| PNG | MOV, MKV, AVI | Yalnızca CPU | Evet |
| QuickTime Animation | MOV | Yalnızca CPU | Evet |
| FFV1 | MP4, MOV, MKV, AVI | Yalnızca CPU | Evet |
| Hareketli PNG | APNG | Yalnızca CPU | Evet |
| GIF | GIF | Yalnızca CPU | Arka Plan Alfası 128'in altında |

Kodlayıcı kullanılabilirliği derlemenize ve cihazınıza bağlıdır. H.264, H.265
ve AV1'in yazılım kodlayıcıları da vardır. Android, cihaz sağladığında H.264
ve H.265 için yazılım MediaCodec kodlayıcılarını kullanabilir.

### Ses

| Ses kodeki | Bağımsız ses dosyaları | Video kapsayıcıları |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | Yok | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | Yok | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16-bit) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

### Altyazılar ve düz metin

| Biçim veya seçenek | Çıktı |
| --- | --- |
| **YTT** | YouTube biçimlendirmesi, yerleşim, ruby ve zamanlamalı aralıklar. |
| **ASS** | Biçimlendirme, yerleşim, döndürme ve zamanlamalı görünümler. Dikey metin yatay hale gelir. |
| **WebVTT** | Vurgu, ruby, işaret içi zamanlama, desteklenen CSS ve yerleşim. Döndürülen metin yatay hale gelir. |
| **SRT** | Metin ve vurgu. Ruby, `base (annotation)` olur. |
| **TXT** | Satır sonları ve altyazılar arasında boş satırlar içeren altyazı metni. |
| **İzler** | Etkin izleri birleştirin veya iz başına bir dosyayı `name-track-N.extension` olarak dışa aktarın. Boş altyazılar atlanır. |

<span id="command-line-rendering"></span>
Başsız terminal işleme için [CLI](cli.md#render-a-project) bölümüne bakın.
