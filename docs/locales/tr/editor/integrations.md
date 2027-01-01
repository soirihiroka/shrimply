# Entegrasyonlar

Harici uygulamaları, yapay zekâ arka uçlarını, kamera RAW çözücülerini ve kod tamamlamalarını **Ayarlar → Entegrasyonlar** altından yapılandırın (`shrimply` ve `ebi` araçlarını `PATH` yolunuza yüklemek için bkz. [CLI](cli.md)):

- [Medya bağlantılarını yapıştır](media.md#pasting-media-links), yt-dlp ile YouTube ve X'ten içe aktarmanıza veya doğrudan bir Pixabay dosya bağlantısını içe aktarmanıza olanak tanır.
- [Blender](integrations/blender.md): `.blend` sahnelerini doğrudan video izlerinde işleyin ve Denetleyici içinde sahneleri, görünüm katmanlarını ve kameraları seçin (yalnızca yerel masaüstü projeleri; [Project Server](../servers/project-server.md) ile uyumlu değildir).
- [Manim](integrations/manim.md): ManimGL Python sahnelerini zaman çizelgesinde çalıştırın ve parametreleri Denetleyici kontrolleri olarak kullanıma sunun (yalnızca yerel masaüstü projeleri; [Project Server](../servers/project-server.md) ile uyumlu değildir).
- [Özgür Olmayan Kodekler](integrations/nonfree-codecs.md): masaüstünde RED R3D (`.r3d`) ve Blackmagic RAW (`.braw`) kliplerinin kodunu çözün.
- [Yerel Yapay Zekâ](integrations/local-ai.md): kendi barındırdığınız bir [Çıkarım Sunucusu](../servers/compute-server.md) aracılığıyla konuşma transkripsiyonu ve sentezi, ses dönüştürme, video ve ses üretimi, SAM 2 segmentasyonu, 3B kamera takibi ve önizleme OCR.
- [Google AI](integrations/google-ai.md): bir Google AI API anahtarı kullanarak bulut tabanlı video ve ses üretimi.
- [GitHub Copilot](integrations/copilot.md): Kaynak düzenleyicide [özellik ifadeleri](../ebi/expressions.md) ve `.ebi` dosyaları için satır içi tamamlamalar.

## Kaynak güveni

Blender ve Manim dosyaları kullanıcı hesabınız altında kod çalıştırır; bu
nedenle Shrimply güvenilmeyen bir yolu incelemeden veya işlemeden önce onay
ister:

- **N dosyaya güven**, gelecekteki düzenlemelerde tam olarak bu dosya yollarını onaylar.
- **N klasöre güven**, yeni oluşturulan dosyalar da dahil olmak üzere bu klasörlerin altındaki her şeyi onaylar.

Onaylar `.shrimplydb` proje dosyalarının içinde değil **Ayarlar → Güven** (Güvenilen
Kaynaklar) bölümünde saklanır; bir dosyayı güvenilen bir yolun dışına taşımak
yeniden onay istemine neden olur. Güven, söz konusu dosyanın içe aktardığı veya
çalıştırdığı her şey için geçerlidir. Bu bir korumalı alan değildir; yalnızca
denetlediğiniz veya güvendiğiniz dosyaları onaylayın.

[Ebi](../ebi/quickstart.md) (`.ebi`) sahneleri harici programlar çalıştırmadan
Ebi'nin sınırlandırılmış yorumlayıcısı içinde çalışır.
