# Dışa Aktar

Zaman çizelgesini video, animasyon, ses veya altyazı dosyalarına işlemek için
üst çubukta **Dışa Aktar** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) düğmesine
tıklayın.

## Düzenlenebilir zaman çizelgeleri

Masaüstünde **Dışa aktar → Dosya türü** altında bir zaman çizelgesi biçimi seçin. Kaynak dosyaları zaman çizelgesiyle birlikte saklayın ve taşırsanız yeniden bağlayın.

Kesimleri ve yerel medya bağlantılarını dışa aktarır. Efektler, başlıklar, altyazılar ve iç içe sekanslar dahil edilmez.

- **Final Cut Pro 7 XML** (`.xml`) — Adobe Premiere Pro, DaVinci Resolve
- **Final Cut Pro XML** (`.fcpxml`) — Final Cut Pro
- **OpenTimelineIO** (`.otio`) — DaVinci Resolve, Kdenlive
- **CMX 3600 EDL** (`.edl`) — Yalnızca görüntü kesimleri. Tek bir video kanalını etkinleştirin. Ses ve efektler dahil edilmez.

<span id="export-types"></span>

## Video ve animasyon

GIF, Hareketli PNG, PNG, QuickTime Animation ve FFV1 dışındaki tüm video
kodekleri çift sayılı tuval genişliği ve yüksekliği (2'ye bölünebilir)
gerektirir.

| Video kodeki | Kapsayıcılar | Donanım kodlayıcıları | Şeffaflık |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux ve Windows), VA-API (Linux'ta AMD ve Intel), VideoToolbox (macOS), MediaCodec (Android), WebCodecs (Web) | Hayır |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux ve Windows), WebCodecs (Web) | Hayır |
| VP8 | MKV, WebM, AVI | CPU (desteklenen yerlerde WebCodecs ile birlikte) | MKV ve WebM (masaüstü) |
| VP9 | MP4, MKV, WebM, AVI | CPU (desteklenen yerlerde WebCodecs ile birlikte) | MKV ve WebM (masaüstü) |
| ProRes | MOV, MKV, AVI | Yalnızca CPU | 4444 ve 4444 XQ profilleri |
| PNG | MOV, MKV, AVI | Yalnızca CPU | Evet |
| QuickTime Animation | MOV | Yalnızca CPU | Evet |
| FFV1 | MP4, MOV, MKV, AVI | Yalnızca CPU | Evet |
| Hareketli PNG | APNG | Yalnızca CPU | Evet |
| GIF | GIF | Yalnızca CPU | Arka Plan Alfası `128` altında |

H.264, H.265 ve AV1 masaüstünde CPU yedek kodlayıcıları da içerir ve Android,
cihaz tarafından sağlandığında yazılım MediaCodec kodlayıcılarına geri
dönebilir. [Web düzenleyicisinde](web.md) dışa aktarma iletişim kutusu, kodlama
öncesinde çözünürlük ve kare hızını tarayıcının WebCodecs yeteneklerine göre
doğrular.

### Tek kare dışa aktarma

Dışa Aktar iletişim kutusunu açmadan geçerli oynatma kafasında sabit bir PNG
yakalamak için, zaman çizelgesindeki bir video klibine veya video izine sağ
tıklayın ve **Kareyi Kopyala** veya **Kareyi Kaydet…** seçeneğini seçin.

## Ses

Seçili ses kliplerini doğrudan dışa aktarmak için zaman çizelgesinde üzerlerine
sağ tıklayıp **Sesi Dışa Aktar…** seçeneğini seçin veya ana **Dışa Aktar**
iletişim kutusunda yalnızca ses içeren bir biçim seçin:

| Ses kodeki | Bağımsız ses dosyaları | Video kapsayıcıları |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | Yok | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | Yok | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16-bit) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

## Altyazılar ve düz metin

Video kapsayıcıları altyazı akışlarını doğrudan gömebilir (MP4/MOV içinde
`MOV_TEXT`, WebM içinde `WebVTT`, MKV içinde `SubRip`) veya bağımsız altyazı
dosyaları dışa aktarabilirsiniz:

| Biçim veya seçenek | Çıktı |
| --- | --- |
| YTT | YouTube biçimlendirmesi, yerleşim, ruby açıklamaları ve zamanlamalı aralıklar. |
| ASS | Biçimlendirme, yerleşim, döndürme ve zamanlamalı görünümler (dikey metin yatay hale gelir). |
| WebVTT | Vurgu, ruby, işaret içi zamanlama, desteklenen CSS ve yerleşim (döndürülen metin yatay hale gelir). |
| SRT | Metin ve vurgu (ruby, `base (annotation)` olur). |
| TXT | İşaretler arasında satır sonları ve boş satırlar içeren düz metin. |
| İzler | Etkin izleri tek bir dosyada birleştirin veya iz başına `name-track-N.ext` olarak dışa aktarın (boş işaretler atlanır). |

<span id="command-line-rendering"></span>
Başsız terminal işleme için [CLI](cli.md#render-a-project) bölümüne bakın.
