# Sunucular

Shrimply, sunucu olmadan yerel olarak düzenleme ve dışa aktarma yapar. Her ikisi
de **Ayarlar → Sunucular** altında yapılandırılan iki isteğe bağlı kendi
barındırdığınız sunucu, ortak düzenleme ve uzak GPU çıkarımı ekler.

| Sunucu | Ayarlar bölümü | Amaç | Varsayılan bağlantı noktası | Oturum açma |
| --- | --- | --- | --- | --- |
| [Proje Sunucusu](project-server.md) | Proje Sunucuları | Paylaşılan projeler, revizyon geçmişi, eşitlenen medya ve canlı yakalama aktarımı | `27486` | Kullanıcı adı ve parola |
| [Hesaplama Sunucusu](compute-server.md) | Çıkarım Sunucuları | Konuşmadan metne, metinden konuşmaya, ses dönüştürme, önizleme OCR, SAM 2 bölütleme, 3B kamera takibi ve video oluşturma | `27487` | Yok (güvenilir ağ veya vekil sunucu) |

## Hangi sunucu çalıştırılmalı

- Tek başına yerel düzenleme için hiçbir sunucuya gerek yoktur.
- Paylaşılan zaman çizelgelerinde iş birliği yapmak, makineler arasında medya
  eşitlemek veya [CLI](../editor/cli.md) üzerinden proje revizyonlarını yönetmek
  için bir [Proje Sunucusu](project-server.md) çalıştırın.
- x86-64 Linux makinede (CUDA modelleri için NVIDIA GPU ile veya desteklenen
  modeller için yalnızca CPU ile) bir [Hesaplama Sunucusu](compute-server.md)
  çalıştırın ve bunu **Ayarlar → Sunucular → Çıkarım Sunucuları** altına ekleyin.
  Sunucu barındırmadan bulut video ve ses oluşturma için bir
  [Google AI API anahtarı](../editor/integrations/google-ai.md) kullanın.

Her iki sunucuyu da kaynaktan derlemek veya çalıştırmak için
[Sunucu Geliştirme](development.md) sayfasına bakın.
