# Medya

## Dosya ekleme ve desteklenen biçimler

Dosyaları [Zaman Çizelgesi](timeline.md) veya Medya Havuzu'na sürükleyin ya da
bir iz seçip **Ekle → Medya İçe Aktar…** (veya altyazı izinde **Altyazıları İçe Aktar…**) seçeneğini kullanın. Video ve ses dosyaları video veya ses izlerine;
WebVTT dosyaları altyazı izlerine yerleştirilir.

### Medya bağlantısı yapıştırma

Masaüstünde zaman çizelgesine bir YouTube veya X (Twitter) video bağlantısı ya da doğrudan bir Pixabay dosya bağlantısı yapıştırın. **Metni yapıştır**, orijinal metni oynatma kafasına ekler. **Medyayı yapıştır**, o konuma bir dosya içe aktarır ve herkese açık bağlantıyı Medya Havuzu içindeki **Kaynak URL** altına kaydeder. Paylaşılan projeler içe aktarılan dosyayı normal eşitleme yoluyla yükler.

- **YouTube ve X**, PATH yolunuzdaki [yt-dlp yürütülebilir dosyasını](https://github.com/yt-dlp/yt-dlp#installation) kullanır. Belirli bir kurulumu kullanmak için mutlak yolunu **Ayarlar → Entegrasyonlar → yt-dlp** altına girin. Flatpak ana bilgisayar kurulumunu kullanır. Ses ve videoyu birleştirmek için FFmpeg yükleyin. Tam YouTube desteği için [yt-dlp-ejs ve desteklenen bir çalışma zamanı](https://github.com/yt-dlp/yt-dlp/wiki/EJS) (örneğin Deno veya Node.js) yükleyin. Resmi yt-dlp yürütülebilir dosyaları yt-dlp-ejs içerir. Shrimply kişisel yt-dlp yapılandırma dosyalarını yoksayar ve tek bir kayıtlı video içe aktarır.
- **Pixabay**, `cdn.pixabay.com` üzerindeki doğrudan medya dosyalarını ve `pixabay.com/get/` altındaki indirme bağlantılarını destekler. Pixabay öğe sayfaları medya olarak içe aktarılamaz.

Shrimply, her YouTube veya X medya yapıştırma işlemi için yüklü yt-dlp'yi başlatır. Bir site değişirse [yt-dlp'yi yüklemek için kullandığınız paket yöneticisiyle güncelleyin](https://github.com/yt-dlp/yt-dlp#update) veya resmi bağımsız ikili dosya için `yt-dlp -U` komutunu çalıştırın. Aynı Shrimply sürümünü kullanmaya devam edebilirsiniz.

### MKV ve WebM yeniden paketleme (remuxing)

MKV ve WebM dosyalarını doğrudan zaman çizelgesine ekleyebilirsiniz. Başka bir düzenleyiciden [bir zaman çizelgesi içe aktardığınızda](interchange.md), Shrimply akışları uyumlu bir MP4 veya MKV dosyasına kopyalar. Orijinal dosya yerinde kalır. Kopyalama işlemi bir izi, alfa kanalını veya ek paket verilerini kaybedecekse içe aktarma durur.

### Desteklenen biçimler

| Kategori | Biçimler |
| --- | --- |
| Zaman çizelgesi video kapsayıcıları | MP4, MOV, MKV, WebM |
| Video kodekleri | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 ve GPU arka ucunuzun FFmpeg donanım kod çözücüsü tarafından desteklenen kodekler |
| Kamera RAW (masaüstü eklentisi) | [Özgür Olmayan Kodekler](integrations/nonfree-codecs.md) aracılığıyla RED R3D (`.r3d`) ve Blackmagic RAW (`.braw`) |
| Görseller ve belgeler | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG ve PDF |
| Katmanlı çizimler | Photoshop (`.psd`) ve Krita (`.kra`, statik veya hareketli) |
| Ses | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus ve WAV |
| Altyazılar | WebVTT (`.vtt`) |
| 3B içerik | OBJ, GLB, PLY ve 3D Gaussian Splatting |
| Prosedürel ve harici sahneler | [Ebi](#ebi-clips) (`.ebi` / `.sanim`), [Blender](integrations/blender.md) (`.blend`) ve [Manim](integrations/manim.md) (`.py`) |

Diğer video düzenleyicilerden proje dönüştürmek için [İçe Aktar](interchange.md)
sayfasına bakın. Üretilen konuşma, video ve ses klipleri için
[Yerel Yapay Zeka](integrations/local-ai.md) ve [Google AI](integrations/google-ai.md)
sayfalarına bakın.

## Krita ve katmanlı görseller

PSD ve `.kra` klipleri Denetçi'de tek tek katman görünürlüğü anahtarları sunar.
Hareketli `.kra` dosyaları, son kare de dahil olmak üzere Krita'da kaydedilen
kare hızını ve oynatma aralığını kullanır:

- **Video** (kare çizimlerini, opaklık anahtar karelerini ve hareketli Serbest
  Dönüşüm maskelerini oynatır) ile **Video** (dosya kaydedildiğinde etkin olan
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

`.obj`, `.glb`, `.ply` veya 3D Gaussian Splatting dosyalarını bir video izine içe aktarın ya da **Ekle → Klip ekle… → 3B Sahne** ile boş bir sahne oluşturun. `.obj` sahnelerinde [3B Sahne değiştiricileri](effects.md#modifier-catalog) aracılığıyla ışıklar, zemin düzlemleri ve 3B ilkel nesneler ekleyin. 3B kamerayı başka bir izdeki canlı çekimle eşleştirmek için bkz. [3B kamera takibi](integrations/local-ai.md#segmentation-tracking-and-ocr).

Bir 3B Sahne klibi seçin ve Shrimply'nin sahneyi önizleme ve dışa aktarmada nasıl çizeceğini seçmek için **Oluşturma Stili → Sahne Oluşturucu** bölümünü açın. **Işın izleme** varsayılandır. Tüm kamera türlerini, ortam aydınlatmasını, zemin düzlemlerini, gölgeleri, yansımaları ve PBR, Toon ile Derinlik gölgelendiricilerini destekler.

Perspektif veya ortografik bir kamerayla, derinlik testi yapılmış ağlar, 3B şekiller ve 3B metinler için **Rasterleştirme** seçeneğini seçin. Bu mod dağınık aydınlatma, köşe renkleri ve temel renk dokularını kullanır. İzlenen bir kamera için projeksiyon klip boyunca perspektif olarak kalmalıdır. Kayıtlı ışın izleme ayarlarını geri yüklemek için **Işın izleme** moduna geri dönün.

## Altyazılar

Bir altyazı izi ekleyin ve bir `.vtt` dosyası sürükleyin (**Ekle → Altyazıları İçe Aktar…**), işaretleri elle oluşturun veya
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
