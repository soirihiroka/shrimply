# Değiştiriciler

Değiştiriciler bir klibin nasıl göründüğünü veya duyulduğunu değiştirir. Bir klip seçin ve bir değiştirici
ekleyip ayarlarını düzenlemek için Denetçide **Efekt** sekmesini açın.

## Değiştiriciler nasıl birleşir

Her değiştirici, kendisinden bir üsttekinin sonucu üzerinde çalışır. Bir başlık için arka plan
oluşturmak üzere gün batımındaki sıcak tonları öne çıkarmak için **Renk düzeltme**,
güneşi çerçevelemek için **Kırp** ve metnin arkasındaki ayrıntıları yumuşatmak için **Gauss bulanıklığı**
kullanabilirsiniz.

![Ham çekimden daha sıcak renklere, kare kırpmaya ve yumuşak bulanıklığa kadar her adımda aynı gün batımı.](../img/editor-modifier-stages.svg)

Kullanılabilir değiştiriciler klibe ve halihazırda uygulanan efektlere bağlıdır.
**Vektörleştir**, bir görüntüyü vektör efektleri ve [geçişler](transitions.md#visual-intros-and-outros)
için yollara dönüştürür. **Rasterleştir**, şekiller veya 3D sahneler gibi içerikleri bulanıklık benzeri
efektler için piksellere dönüştürür.

Bir efekti yeniden kullanmak için kartında **Kopyala** seçeneğini, ardından hedef klipte
**Değiştiricileri Yapıştır** seçeneğini kullanın. **Özellikleri Değiştir** (<kbd>Ctrl+Shift+V</kbd> / <kbd>⌘⇧V</kbd>)
hedef klipteki tüm özellikleri ve değiştiricileri değiştirir.

## Yerleşik klip kartları

Değiştirici yığınının üstünde görsel klipler sabit kartlar sunar:

- Oynatma; hızı (kesin kesirler; negatif değerler tersten oynatır), kare hızı sınırlamasını
  (Yerel veya hem görsellere hem de anahtar karelere uygulanan özel bir hız) ve yineleme modunu
  (Yinele, Ping Pong, Tut veya Boş) kontrol eder.
- Sabitleme, L1 ve MeshFlow kamera sabitleme sunar (alfa maskeli bir video akışı
  etkinken devre dışıdır).
- Birleştirme; görünürlüğü, üst örneklemeyi, opaklığı, karışım modunu ve kart düzeyinde
  bir alfa maskesini kontrol eder.
- Dönüştürme ve Hareket bulanıklığı; konum, ölçek, döndürme, tutturma noktası ile obtüratör
  açısı, faz ve örnek sayısını ayarlar.

İçe aktarılan ses klipleri, [içe aktarılan proje](interchange.md) başka bir düzey belirtmedikçe 0 dB’de bir
Kazanç değiştiricisiyle başlar. Bunu diğer herhangi bir değiştirici gibi yeniden sıralayabilir, devre dışı
bırakabilir veya silebilirsiniz.

## İşleme önbelleği

Ayrı bir proxy menüsü yerine, görsel veya ses yığınında önceden işlemek istediğiniz noktaya bir
Önbellek (Cache) değiştiricisi ekleyin:

- Raster görsel kliplerde Cache ekleyin, bir H.265 ön ayarı (Kompakt, Dengeli,
  Yüksek veya Kayıpsız) seçin ve **Pişir** (üstteki değişikliklerden sonra **Yeniden Pişir**) düğmesine tıklayın.
- Ses kliplerinde Cache ekleyin, Opus (Kompakt, Dengeli, Yüksek) veya FLAC
  Kayıpsız seçin ve **Pişir** / **Yeniden Pişir** düğmesine tıklayın.

## Maskelemenin üç yolu

| Yaklaşım | Nasıl kurulur | Tipik kullanım |
| --- | --- | --- |
| Kart başlığı maskesi | Birleştirme (raster çıktıda) veya Cache dışındaki herhangi bir raster değiştirici kartının başlığındaki Maske simgesine tıklayın. | Opaklığı veya tek bir efekti (bulanıklık ya da renk düzenleme gibi) tuvalde çizilen, geçiş yumuşatma, yuvarlaklık ve ters çevirme denetimli bir Dikdörtgen, Elips veya Çokgenle sınırlamak. |
| Klipten klibe Maske değiştiricisi | Raster Maske değiştiricisini ekleyin, ardından Denetçideki **Kaynak** düğmesini zaman çizelgesindeki başka bir görsel klibin üzerine sürükleyin. | Başka bir izdeki animasyonlu metni, şekilleri, videoyu veya Ebi sahnesini canlı alfa ya da luma maskesi olarak kullanmak. |
| Segment Anything 2 | Segment Anything 2 (veya Saydam Dolgu) ekleyin, önizleme tuvaline ön plan/arka plan noktaları veya bir kutu yerleştirin ve **Analiz Et** düğmesine tıklayın. | Bir [Çıkarım Sunucusu](../servers/compute-server.md) üzerinden video kareleri boyunca hareketli nesneleri izlemek ve ayırmak. |

## Değiştirici kataloğu

| Aşama veya iz | Değiştiriciler |
| --- | --- |
| 3D Sahne (`.obj`) | Zemin, Nokta Işık, Güneş, 3D Nesne, 3D Şekil, 3D Metin |
| Vektör | Dönüştürme, Opaklık, Yinele, Titrek yol, Yol ofseti (yalnızca Paint), HSV, Metin maskesi (yalnızca Metin) |
| Raster: dönüştürme ve sınırlar | Dönüştürme, Kırp (yüzde veya piksel), Köşe Sabitleme, Doku sınırları, Örnekleme, Lens bozulması |
| Raster: renk ve ton | Renk düzeltme, Renk derecelendirme, Kanal mikseri, Çift ton, Ters çevir, Posterleştir, Eşik, Renk taklidi (Dithering) |
| Raster: bulanıklık, parıltı ve keskinleştirme | Gauss bulanıklığı, Yönlü bulanıklık, Radyal bulanıklık, Yakınlaştırma bulanıklığı, Keskinleştir, Parıltı, Vinyet |
| Raster: anahtarlama, maskeler ve önbellek | Opaklık, Chroma key, Luma key, Maske, Segment Anything 2, Saydam Dolgu, Alfa dış çizgisi, Gölge, Cache |
| Raster: stilize ve bükme | Kuwahara, Mozaik, Yarım ton, CRT, Gürültü, Kromatik sapma, Kenar algılama, Kabartma, Aşındırma, Balık gözü, Girdap, Şişkinlik, Dalga, Ayna, Kaleydoskop, Yer değiştirme haritası |
| Ses | Cache, Kazanç, Pan, Perde, Gürültü azaltma (RNNoise / DeepFilterNet), 3 bantlı EQ, Filtre, Gürültü kapısı, Stereo genişlik, Tremolo, Bitcrusher, Koro, Kompresör, Sınırlayıcı, Yankı (Reverb), Yakın çekim, Telefon mikrofonu, Eko, Bozulma, [Ses Değiştirme](integrations/local-ai.md#speech-and-voice) |

## Anahtar kareler, eğriler ve ifadeler

Denetçideki canlandırılabilir özelliklerin Anahtar Kareler ve İfade anahtarları bulunur:

- Anahtar kare grafiği; RawValue modunda skaler değerleri, Speed modunda uzamsal veya renk
  hızını, Step modunda ise ayrık seçimleri düzenler; 73 yumuşatma ön ayarı
  (varsayılan olarak Manim Smooth) ile <kbd>Ctrl+C</kbd> / <kbd>Ctrl+V</kbd>
  (<kbd>⌘C</kbd> / <kbd>⌘V</kbd>) anahtar kare kopyalama ve yapıştırma desteği sunar.
- Bir özelliğin yanındaki kod anahtarı, özelliğin geçerli `value` değerinden bir [Ebi ifadesi](../ebi/expressions.md)
  hesaplar (örneğin `value + sin(t * 4) * 20`) ve Sinyaller altında klipler arasında sinyal
  yönlendirebilir.

## Paint klipleri ve araçları

Bir Paint klibi seçmek (**Ekle → Klip ekle… → Paint** ile oluşturulur), Önizleme bölmesinin sol çubuğuna
vektör çizim araçları ekler:

| Araç | Kısayol | İşlem |
| --- | --- | --- |
| Kalem | <kbd>B</kbd> | Vektör darbeleri çizer (<kbd>[</kbd> / <kbd>]</kbd> fırça boyutunu ayarlar; renk örnekleri fırça dokusu seçer). |
| Dolgu | <kbd>F</kbd> | Kapalı alanları doldurur. |
| Silgi | <kbd>E</kbd> | Darbe parçalarını siler. |
| Noktaları ayarla | <kbd>Ctrl</kbd> basılı tutun | Mevcut darbelerdeki kontrol noktalarını yeniden şekillendirir. |
| Darbe Dönüştürme | <kbd>T</kbd> | Seçili darbeleri taşır, ölçeklendirir veya döndürür. |
| Soğan kabuğu | −1 / +1 | Kare kare animasyon için bitişik Paint karelerini üst üste bindirir. |
