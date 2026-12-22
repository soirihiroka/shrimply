# Medya

## Dosya ekleme ve desteklenen biçimler

Dosyaları [Zaman Çizelgesi](timeline.md) veya Medya Havuzu'na sürükleyin ya da
bir iz seçip **Ekle → Medya İçe Aktar…** (veya altyazı izinde **Altyazı İçe
Aktar…**) seçeneğini kullanın. Video ve ses dosyaları video veya ses izlerine;
WebVTT dosyaları altyazı izlerine yerleştirilir.

### Medya bağlantısı yapıştırma

Masaüstünde zaman çizelgesine bir bağlantı yapıştırıp **Metni yapıştır** veya **Medyayı yapıştır** seçeneğini belirleyin. İçe aktarılan medya kaynak URL’sini korur. YouTube ve X için bilgisayarınızdaki [yt-dlp](https://github.com/yt-dlp/yt-dlp#update) kullanılır. Paket yöneticinizle güncelleyebilirsiniz. Pixabay sayfalarında indirilecek dosyayı tarayıcıda seçin.

### MKV ve WebM yeniden paketleme (remuxing)

Bir `.mkv` veya `.webm` dosyasını açtığınızda, akışları aynı klasörde yeni bir
`.mp4` dosyasına kayıpsız kopyalamadan önce onay istenir (mevcut `.mp4`
dosyalarının üzerine asla yazılmaz). Ekleme sonrasında bir iletişim kutusu
orijinal dosyayı saklamayı veya silmeyi önerir; saklamak varsayılandır ve iptal
ya da hata durumunda dosya asla silinmez. Uyumsuz kodek, ek dosya veya VP9 alfa
paketi içeren dosyalar yeniden paketlenemez.

### Desteklenen biçimler

| Kategori | Biçimler |
| --- | --- |
| Zaman çizelgesi video kapsayıcıları | MP4 ve MOV |
| Yeniden paketlenen video girdileri | MKV ve WebM (içe aktarırken kayıpsız olarak MP4'e kopyalanır) |
| Video kodekleri | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 ve GPU arka ucunuzun FFmpeg donanım kod çözücüsü tarafından desteklenen kodekler |
| Kamera RAW (masaüstü eklentisi) | [Özgür Olmayan Kodekler](integrations/nonfree-codecs.md) aracılığıyla RED R3D (`.r3d`) ve Blackmagic RAW (`.braw`) |
| Görseller ve belgeler | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG ve PDF |
| Katmanlı çizimler | Photoshop (`.psd`) ve Krita (`.kra`, statik veya hareketli) |
| Ses | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus ve WAV |
| Altyazılar | WebVTT (`.vtt`) |
| 3B içerik | OBJ, GLB, PLY ve 3D Gaussian Splatting |
| Prosedürel ve harici sahneler | [Ebi](#ebi-clips) (`.ebi` / `.sanim`), [Blender](integrations/blender.md) (`.blend`) ve [Manim](integrations/manim.md) (`.py`) |

Diğer video düzenleyicilerden proje dönüştürmek için [İçe Aktar](import.md)
sayfasına bakın. Üretilen konuşma, video ve ses klipleri için
[Yerel Yapay Zeka](integrations/local-ai.md) ve [Google AI](integrations/google-ai.md)
sayfalarına bakın.

## Krita ve katmanlı görseller

PSD ve `.kra` klipleri Denetçi'de tek tek katman görünürlüğü anahtarları sunar.
Hareketli `.kra` dosyaları, son kare de dahil olmak üzere Krita'da kaydedilen
kare hızını ve oynatma aralığını kullanır:

- **Video** (kare çizimlerini, opaklık anahtar karelerini ve hareketli Serbest
  Dönüşüm maskelerini oynatır) ile **Tek Kare** (dosya kaydedildiğinde etkin olan
  kareyi ve dönüşüm maskesini dondurur; klip uzunluğunu ve katman anahtarlarını
  korur) arasında geçiş yapmak için Denetçi'de **Krita → Mod** menüsünü açın.
- Krita ses bağlantıları yok sayılır (ses dosyalarını bir ses izine ayrı olarak
  içe aktarın). Bükme (warp), kafes (cage), sıvılaştırma (liquify) ve ağ (mesh)
  maskeleri desteklenmez.

## Ebi klipleri

Bir `.ebi` dosyasını video izine sürükleyin veya **Medya Havuzu → + → Yeni Ebi
Dosyası** üzerinden gömülü bir betik oluşturun (eski `.sanim` dosyaları da
çalışır). Betiği, içe aktarılan bir modülü veya bir veri dosyasını kaydetmek
klibi otomatik olarak yeniden yükler:

- [`reflect(...)`](../ebi/variables.md#reflected-inputs) ile tanımlanan değerler
  Efekt sekmesinde Denetçi denetimleri olarak görünür ve `export` / `sig`
  değerleri Signals altında klipler arasında bağlanır (veya `shrimply ebi get`
  ve `shrimply ebi set` ile yönetilir).
- Betiği düzenlemek için Denetçi'de **Kaynak** sekmesine geçin (yalıtılmış
  sahneyi oynatmak için **Önizleme**yi açın) ya da canlı Ebi Öğe Ağacını
  incelemek ve tuvalde öğe seçmek için [Kapsamlar](index.md#scopes-and-audio-monitor)
  bölmesini açın.
- Adlandırılmış [`wait_until("cue", at=...)`](../ebi/animation.md#sync-with-narration)
  işaretleri klibin alt kenarı boyunca görünür. Sonraki işaretleri kaydırmadan
  duraklamaları anlatımla yeniden zamanlamak için bir işaretçiyi zaman çizelgesinde
  yatay olarak sürükleyin (veya Denetçi'de zaman damgasını düzenleyin).

## 3B içerik

`.obj`, `.glb`, `.ply` veya 3D Gaussian Splatting dosyalarını bir video izine
içe aktarın ya da **Ekle → Klip ekle… → 3B Sahne** ile boş bir sahne oluşturun.
`.obj` sahnelerinde [3B Sahne değiştiricileri](effects.md#modifier-catalog)
aracılığıyla ışıklar, zemin düzlemleri ve 3B temel şekiller ekleyin. 3B kamerayı
başka bir izdeki gerçek çekimlerle eşleştirmek için
[3B kamera izleme](integrations/local-ai.md#segmentation-tracking-and-ocr)
bölümüne bakın.

## Altyazılar

Bir altyazı izi ekleyin ve bir `.vtt` dosyası sürükleyin (**Ekle → Altyazı İçe
Aktar…**), işaretleri elle oluşturun veya
[Yerel Yapay Zeka konuşmadan metne](integrations/local-ai.md#speech-and-voice)
özelliğiyle bir ses izini yazıya dökün:

- **Metin** sekmesinde metnini ve yazım yönünü (Yatay, Dikey RTL, Dikey LTR,
  Döndürülmüş LTR, Döndürülmüş RTL) düzenlemek için bir altyazı klibi seçin.
- **Efekt** sekmesinde klip bazlı Düzen ve Görünüm geçersiz kılmalarını (yazı
  tipi, ölçek, metin/arka plan renkleri ve kenar stili) açıp kapatın.
- Proje genelinde altyazı yazı tipi boyutunu ve arka planını **Ayarlar →
  Görünüm** altında, iz dil etiketlerini **İz** altında ve altyazı çıktı
  seçeneklerini [Dışa Aktar](export.md#captions-and-plain-text) bölümünde
  ayarlayın.
