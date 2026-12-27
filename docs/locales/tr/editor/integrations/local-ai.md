# Yerel Yapay Zeka

Shrimply herhangi bir yapay zeka hizmeti etkinleştirilmeden yerel olarak
çalışır. İsteğe bağlı konuşma, içerik oluşturma, bölütleme, kamera takibi ve OCR
araçları kendi barındırdığınız bir
[Hesaplama Sunucusu](../../servers/compute-server.md) üzerinde çalışır. GPU
sunucusu barındırmadan bulut tabanlı video ve ses oluşturmak için
[Google AI](google-ai.md) sayfasına bakın.

## Çıkarım Sunucusu bağlama

Bir [Hesaplama Sunucusu](../../servers/compute-server.md) çalıştırın ve URL'sini
(örneğin `http://127.0.0.1:27487`) **Ayarlar → Sunucular → Çıkarım Sunucuları**
bölümüne ekleyin; ardından **Hesaplama** altında etkin cihazı seçin.

## Konuşma ve ses

| Araç | Nasıl kullanılır | Arka uç |
| --- | --- | --- |
| Deşifre Et | Zaman çizelgesinde bir ses klibine veya ses izine sağ tıklayın ve zaman damgalı [altyazılar](../media.md#captions) oluşturmak için **Deşifre Et**'i seçin. | Çıkarım Sunucusu (CUDA veya CPU) |
| Metinden Konuşmaya | Bir ses izinde **Ekle → Klip ekle… → Metinden Konuşmaya** seçeneğini seçin, Efekt sekmesinde bir model ve isteğe bağlı referans klibi belirleyin ve **Oluştur**'a tıklayın. | Çıkarım Sunucusu (CUDA veya CPU) |
| Konuşma Oluştur | Altyazı kliplerini seçin (veya bir altyazı izine sağ tıklayın) ve her altyazının süresine uyan ses sentezlemek için **Konuşma Oluştur**'u seçin. | Çıkarım Sunucusu (CUDA veya CPU) |
| Ses Değiştirme | Bir ses klibine Ses Değiştirme ses [değiştiricisini](../effects.md#modifier-catalog) ekleyin ve bir Pneuma ses modeli seçin. | Çıkarım Sunucusu (CUDA veya CPU) |

## Video ve ses oluşturma

Bir video veya ses izinde **Ekle → Klip ekle… → Video Oluşturma** veya **Ses
Oluşturma** seçeneğini seçin. Denetçinin Efekt sekmesinde bir Çıkarım Sunucusu
modeli (CUDA) seçin, isteminizi ve varsa referans medya kliplerinizi girin ve
**Oluştur**'a tıklayın (**Yeniden Oluştur** oluşturulan klibi değiştirir).

## Bölütleme, takip ve OCR

| Araç | Nasıl kullanılır | Arka uç |
| --- | --- | --- |
| Segment Anything 2 | Segment Anything 2 (veya Saydam Dolgu) raster [değiştiricisini](../effects.md#three-ways-to-mask) ekleyin, önizleme tuvaline ön plan/arka plan noktaları veya bir kutu yerleştirin ve **Analiz Et**'e tıklayın. | Çıkarım Sunucusu (CUDA veya CPU) |
| 3B Kamera Takibi | Bir [3B Sahne, `.obj` veya Gaussian Splatting klibinde](../media.md#3d-content) **Kamera kaynağı** ayarını Özel'den bir görsel ize değiştirin, COLMAP veya VGGT-SLAM'i seçin ve **Analiz Et**'e tıklayın. | Çıkarım Sunucusu (COLMAP: CUDA/CPU; VGGT-SLAM: CUDA) |
| Önizleme Metin Seçimi | Oynatmayı duraklatın, [Önizleme sol çubuğunda](../index.md#preview-tool-rail) Metin Seçimi'ne tıklayın ve kopyalamak için video karesindeki metnin üzerinde sürükleyin (<kbd>Ctrl+C</kbd> / <kbd>⌘C</kbd>). | Çıkarım Sunucusu (CUDA veya CPU) |
