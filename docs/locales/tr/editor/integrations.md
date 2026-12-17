# Entegrasyonlar

Harici uygulamaları, yapay zeka arka uçlarını, kamera RAW kod çözücülerini ve
kod tamamlamalarını **Ayarlar → Entegrasyonlar** altında yapılandırın (`shrimply`
ve `ebi` komutlarını `PATH` yolunuza yüklemek için bkz. [CLI](cli.md)):

- [Blender](integrations/blender.md): `.blend` sahnelerini doğrudan video izlerinde işleyin ve denetçide sahneleri, görünüm katmanlarını ve kameraları seçin.
- [Manim](integrations/manim.md): zaman çizelgesinde ManimGL Python sahnelerini çalıştırın ve parametreleri denetçi kontrolleri olarak dışa açın.
- [Özgür Olmayan Kodekler](integrations/nonfree-codecs.md): masaüstünde RED R3D (`.r3d`) ve Blackmagic RAW (`.braw`) kliplerinin kodunu çözün.
- [Yerel Yapay Zeka](integrations/local-ai.md): kendi barındırdığınız bir [Çıkarım Sunucusu](../servers/compute-server.md) üzerinden konuşma deşifresi ve sentezi, ses dönüştürme, video ve ses oluşturma, SAM 2 bölütleme, 3B kamera takibi ve önizleme OCR özellikleri.
- [Google AI](integrations/google-ai.md): bir Google AI API anahtarı kullanarak bulut tabanlı video ve ses oluşturma.
- [GitHub Copilot](integrations/copilot.md): Kaynak düzenleyicisinde [özellik ifadeleri](../ebi/expressions.md) ve `.ebi` dosyaları için satır içi tamamlamalar.

## Kaynak güveni

Blender ve Manim dosyaları kullanıcı hesabınız altında kod çalıştırır; bu
nedenle Shrimply güvenilmeyen bir yolu incelemeden veya işlemeden önce onay
ister:

- **N dosyaya güven**, gelecekteki düzenlemelerde tam olarak bu dosya yollarını onaylar.
- **N klasöre güven**, yeni oluşturulan dosyalar da dahil olmak üzere bu klasörlerin altındaki her şeyi onaylar.

Onaylar `.shrimp` proje dosyalarının içinde değil **Ayarlar → Güven** (Güvenilen
Kaynaklar) bölümünde saklanır; bir dosyayı güvenilen bir yolun dışına taşımak
yeniden onay istemine neden olur. Güven, söz konusu dosyanın içe aktardığı veya
çalıştırdığı her şey için geçerlidir. Bu bir korumalı alan değildir; yalnızca
denetlediğiniz veya güvendiğiniz dosyaları onaylayın.

[Ebi](../ebi/quickstart.md) (`.ebi`) sahneleri harici programlar çalıştırmadan
Ebi'nin sınırlandırılmış yorumlayıcısı içinde çalışır.
