# Çalışma Alanı

Bir proje oluşturun, tuval boyutlarını ve kare hızını ayarlayın ve dört bölmede
çalışın: solda Denetçi, ortada Önizleme, sağda Kapsamlar (Scopes) ve altta Zaman
Çizelgesi.

![Zaman cetvelinin solunda Zaman Çizelgesi menüsü ve sağda Ses Monitörü ile Shrimply çalışma alanı](../img/editor-workspace-scopes.svg)

## Üst çubuk denetimleri

- Üst çubuktaki üç bölme düğmesinden sol Denetçi (<kbd>Ctrl+1</kbd> /
  <kbd>⌘1</kbd>), alt Zaman Çizelgesi (<kbd>Ctrl+2</kbd> / <kbd>⌘2</kbd>) ve sağ
  Kapsamlar bölmesini açıp kapatın.
- Yeniden adlandırmak için proje adına, Proje Ayarları (Ayarlar, Bilgi ve
  Geçmiş) için kaydırıcı simgesine, işlemek için **Dışa Aktar**
  (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) düğmesine veya uygulama **Ayarlar**
  (<kbd>Ctrl+,</kbd> / <kbd>⌘,</kbd>) ve **Kısayollar** (<kbd>Ctrl+?</kbd> /
  <kbd>⌘?</kbd>) için menü simgesine tıklayın.

## Denetçi, Medya Havuzu ve Kaynak

Sol bölme, geçerli seçiminize uygun olarak sekmelerini değiştirir:

| Seçim | Gösterilen sekmeler | Amaç |
| --- | --- | --- |
| Seçim yok | Medya Havuzu | Proje dosyalarını arayın, **+** (Dosya İçe Aktar… veya Yeni Ebi Dosyası) düğmesine tıklayın, varlıkları izlere sürükleyin ve [Proje Sunucusu](../servers/project-server.md) eşitlemesini yönetin. |
| Video veya ses klibi | Efekt, Kaynak | Efekt sekmesinde oynatma, dönüşümler ve [değiştiricileri](effects.md) ayarlayın ya da Kaynak sekmesinde zaman çizelgesi oynatma kafasını hareket ettirmeden kırpılmamış kaynak medyayı kendi saati üzerinde gezdirin. Akış ayrıntıları için Bilgi (ⓘ) simgesine tıklayın. |
| [Ebi klibi](media.md#ebi-clips) | Efekt, Kaynak (Kaynak / Önizleme) | Efekt, [`reflect(...)`](../ebi/variables.md#reflected-inputs) girdilerini ve Signals bağlantılarını gösterir; Kaynak, yerleşik Ebi kod düzenleyicisi ile yalıtılmış sahne önizlemesi arasında geçiş yapar. |
| [Altyazı klibi](media.md#captions) | Metin, Efekt, Kaynak | Metin sekmesinde metni ve yazım yönünü düzenleyin ya da Efekt sekmesinde Düzen ve Görünüm geçersiz kılmalarını etkinleştirin. |
| [Geçiş](transitions.md) | Efekt, Kaynak | Efekt sekmesinde geçiş türünü ve eğrisini seçin ya da Kaynak sekmesinde A/B gösterimini oynatın. |
| İz veya Yorum | İz / İncele, veya Yorum | İzleri açıp kapatın, altyazı izi dilini ayarlayın veya zaman çizelgesi notlarını düzenleyin. |

## Önizleme araç çubuğu

Önizleme tuvalinin sol kenarı boyunca:

- Performans denetçisini (kare süreleri, Temizle ve JSON Kopyala) açmak için
  canlı FPS sayısına tıklayın.
- Güvenli alan ve hizalama kılavuzlarını açıp kapatın (tuvali yakınlaştırmak
  için kaydırın, kaydırmak için orta tuşla sürükleyin, sığdırmak için orta
  tıklayın).
- Bir [Çıkarım Sunucusu](../servers/compute-server.md) OCR sağladığında,
  oynatmayı duraklatın ve işlenen video karesinden doğrudan metin vurgulayıp
  kopyalamak için Metin Seçimi'ne tıklayın.
- Bir [Boya klibi](effects.md#paint-clips-and-tools) seçildiğinde vektör çizim
  ve soğan kabuğu (onion-skin) araçları aynı çubuğa eklenir.

## Kapsamlar ve Ses Monitörü

Kapsamlar (Scopes), Denetçi'den ayrı olan sağ taraftaki analiz bölmesidir. Bir
klibe odaklanmak Kapsamlar'ı otomatik olarak o klip türünün varsayılan görünümüne
geçirir ve üst menüden istediğiniz zaman başka bir mod seçebilirsiniz:

| Odaklanılan klip | Varsayılan mod | Açılır menüde kullanılabilir modlar |
| --- | --- | --- |
| Video klibi veya seçim yok | Dalga Biçimi (Waveform) | Dalga Biçimi ve RGB Parade (birleştirilmiş karenin canlı GPU renk kapsamları). |
| Ses klibi | Spektrogram | Spektrogram, Frekans Spektrumu, Stereo Dalga Biçimi (Sol ve Sağ), Dalga Biçimi ve RGB Parade. |
| Ebi klibi | Ebi Öğe Ağacı | Üstte canlı öğe ağacı ve altta hesaplanan stil/düzen özellikleri, ayrıca tuval öğe seçici düğmesi (artı Dalga Biçimi ve RGB Parade). |

### Canlı ses seviyesi ölçer

Zaman Çizelgesi menüsünü açmak için zaman cetvelinin solundaki başlığa sağ
tıklayın. Zaman çizelgesinin sağ kenarında dB cinsinden stereo tepe seviyelerini
görmek için **Ses monitörünü göster** seçeneğini açın.
