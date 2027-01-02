# Değiştiriciler

Değiştiriciler bir klibin nasıl göründüğünü veya duyulduğunu değiştirir. Bir klip seçin ve bir değiştirici
ekleyip ayarlarını düzenlemek için Denetçide **Efekt** sekmesini açın.

## Değiştiriciler nasıl birleşir

Her değiştirici, kendisinden bir üsttekinin sonucu üzerinde çalışır. Bir başlık için arka plan
oluşturmak üzere gün batımındaki sıcak tonları öne çıkarmak için **Renk düzeltme**,
güneşi çerçevelemek için **Kırpma** ve metnin arkasındaki ayrıntıları yumuşatmak için **Gaussian bulanıklığı**
kullanabilirsiniz.

![Ham çekimden daha sıcak renklere, kare kırpmaya ve yumuşak bulanıklığa kadar her adımda aynı gün batımı.](../img/editor-modifier-stages.svg)

Kullanılabilir değiştiriciler klibe ve zaten uygulanmış olan efektlere bağlıdır. **Vektörleştirme**, bir görüntüyü vektör efektleri ve [geçişler](transitions.md#visual-intros-and-outros) için yollara dönüştürür. Metin ve şekillere doğrudan **Gaussian bulanıklığı**, **Ters çevir** ve diğer piksel efektlerini ekleyebilirsiniz. Kaynak düzenlenebilir kalır. **Titrek Yol** gibi yol efektlerini ilk piksel efektinden önce yerleştirin. **Dönüştür** efektini bir bulanıklıktan önce veya sonra taşımak, temiz çizimi mi yoksa bulanıklaştırılmış sonucu mu ölçeklendireceğinizi değiştirir.

Örnekleme ızgarasını seçmek istediğinizde **Rasterleştir** kullanın. Görüntülerde ve videolarda da çalışır. İki **Boyut** değerini bağımsız olarak ayarlayın. Örneğin, 1920 × 1080 tuvalde **En Yakın Komşu** yükseltmeli 320 × 270 ızgara her örneğe 6 × 4 bir dikdörtgen verir. Doğrudan blok boyutu kontrolleri için **Pikselleştir** kullanın.

**Piksel en-boy oranı**, yığındaki bu noktada bir örneğin genişliğinin yüksekliğine bölümünü gösterir. Bunu değiştirmek bir sonraki **Dönüştür** efektinin yatay ölçeğini düzenler ve gerekirse ortalanmış bir Dönüştür ekler. Bu ölçeği veya örnek ızgarasını düzenlemek oranı günceller. Ayrı bir esnetme değeri kaydedilmez. Eğilmiş, maskelenmiş veya ifadeyle yönlendirilen bir dönüşüm için dönüşümü doğrudan düzenleyin.

Bir efekti yeniden kullanmak için kartında **Kopyala** seçeneğini seçin, ardından hedef klipte **Değiştiricileri Yapıştır** deyin. **Özellikleri Değiştir** (<kbd>Ctrl+Shift+V</kbd> / <kbd>⌘⇧V</kbd>), hedef klipteki tüm özellikleri ve değiştiricileri değiştirir.

**Videodan bir Inochi2D kuklasını canlandırın**

1. Bir hesaplama sunucusu başlatın. Yüz yakalama, seçili cihazda PyTorch kullanır ve mevcut olduğunda bir CUDA GPU'sunu tercih eder. Yerel bir geliştirme sunucusu için `make dev-compute-server` komutunu çalıştırın. İlk kurulum ağırlıkları indirir ve doğrular. Sunucu imajı çevrimdışı kullanım için bunları içerir.
2. Masaüstü düzenleyicide bir video seçin ve ilk etkin değiştiricisi olarak **Inochi2D** ekleyin. Bir model seçmeden önce **Yakalama sunucusu** seçin. Varsayılan olarak localhost üzerinde çalışır. Uzak bir sunucu, arka plan da dâhil olmak üzere videonun yeniden boyutlandırılmış JPEG karelerini alır. Yalnızca güvendiğiniz bir sunucuyu kullanın.
3. **Model** altında bir `.inp` veya `.inx` dosyası seçin. Kukla video görüntüsünün yerini alır. Orijinali tekrar görmek için değiştiriciyi devre dışı bırakın.

Her karedeki en belirgin yüz, eşleşen baş, göz, kaş ve ağız parametrelerini yönlendirir. `Head:: Yaw-Pitch`, `Eye:: Left:: Blink` ve `Mouth:: Shape` gibi geleneksel adlar otomatik olarak çalışır. Hareketi ayarlamak için **İfade gücü** kullanın ve ikincil hareketi serbest bırakmak veya yeniden başlatmak için **Fizik** özelliğine anahtar kare ekleyin.

Kuklanın kendi dönüşümü vardır. Konum, tuval merkezinden bir kaydırmadır. Ölçeklendirme, ağı çıktı çözünürlüğünde yeniden çizer. İnce ayrıntılar yine de modelin dokularına bağlıdır.

Önizleme, yakalama ve simülasyon çalışırken dinlenme pozunu veya en son çözülen kareyi gösterebilir. Düzenleyici, kuklalar arasında yeniden kullanım için yüz hareketlerini yerel olarak önbelleğe alır. Kuklayı yeniden kadrajlamak yakalamayı ve simülasyonu bozmaz. Dışa Aktar istenen pozu bekler. İlk yakalama başarısız olursa sunucuyu ve modeli kontrol edin, ardından yeniden denemek için değiştiriciyi devre dışı bırakıp tekrar etkinleştirin.

[CLI](cli.md) ile değiştiriciyi eklerken modeli geçirin. Proje, klip kimliği ve dosya yolunu kendinizinkilerle değiştirin. Uygulamak için `--dry-run` parametresini kaldırın.

```sh
shrimply --project shot.shrimplydb clips add-modifier --item-id "$CLIP_ID" --modifier Inochi2D --index 0 --model /path/to/avatar.inx --dry-run
```

Bireysel donanım parametreleri ve fizik sürücüleri üzerinde doğrudan kontrol için bkz. [Ebi'de Inochi2D](../ebi/elements/media.md).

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

### Otomatik ses kısma

Ses klibini seçin ve **Oynatma** bölümünde **Rol** ayarını yapın. Üreteçler ve klavyeler için bu ayar **Çıktı** bölümündedir. Anlatım için **Birincil**, müzik için **Arka Plan** seçin. Oynatma ve dışa aktarma sırasında birincil ses duyulduğunda arka plan sesi 12 dB kısılır. Kısa duraklamalarda kısık kalır, uzun sessizliklerde yavaşça eski düzeyine döner.

Sanatçı adıyla birlikte kapak resmi veya albüm adı ve parça numarası bulunan müzikler arka plan olarak içe aktarılır. Kayıtlar, konuşma olarak etiketlenmiş dosyalar ve bilgileri yetersiz dosyalar birincil ses olarak başlar. Rolü istediğiniz zaman değiştirebilirsiniz.

## İşleme önbelleği

Ayrı bir proxy menüsü yerine, görsel veya ses yığınında önceden işlemek istediğiniz noktaya bir
Önbellek (Cache) değiştiricisi ekleyin:

- Raster görsel kliplerde Cache ekleyin, bir H.265 ön ayarı (Kompakt, Dengeli,
  Yüksek veya Kayıpsız) seçin ve **Önceden işle** (üstteki değişikliklerden sonra **Yeniden işle**) düğmesine tıklayın.
- Ses kliplerinde Cache ekleyin, Opus (Kompakt, Dengeli, Yüksek) veya FLAC
  Kayıpsız seçin ve **Önceden işle** / **Yeniden işle** düğmesine tıklayın.

## Maskelemenin üç yolu

| Yaklaşım | Nasıl kurulur | Tipik kullanım |
| --- | --- | --- |
| Kart başlığı maskesi | Birleştirme (raster çıktıda) veya Cache dışındaki herhangi bir raster değiştirici kartının başlığındaki Maske simgesine tıklayın. | Opaklığı veya tek bir efekti (bulanıklık ya da renk düzenleme gibi) tuvalde çizilen, geçiş yumuşatma, yuvarlaklık ve ters çevirme denetimli bir Dikdörtgen, Elips veya Çokgenle sınırlamak. |
| Klipten klibe Maske değiştiricisi | Raster Maske değiştiricisini ekleyin, ardından Denetçideki **Kaynak** düğmesini zaman çizelgesindeki başka bir görsel klibin üzerine sürükleyin. | Başka bir izdeki animasyonlu metni, şekilleri, videoyu veya Ebi sahnesini canlı alfa ya da luma maskesi olarak kullanmak. |
| Segment Anything 2 | Segment Anything 2 (veya Saydam Dolgu) ekleyin, önizleme tuvaline ön plan/arka plan noktaları veya bir kutu yerleştirin ve **Analiz et** düğmesine tıklayın. | Bir [Çıkarım Sunucusu](../servers/compute-server.md) üzerinden video kareleri boyunca hareketli nesneleri izlemek ve ayırmak. |

## Değiştirici kataloğu

| Aşama veya iz | Değiştiriciler |
| --- | --- |
| 3B Sahne (`.obj`) | Zemin, Nokta Işık, Güneş, 3B Nesne, 3B Şekil, 3B Metin |
| Vektör | Dönüştür, Opaklık, Tekrarla, Titrek yol, Yol kaydırma (yalnızca Boyama), HSV, Metin maskesi (yalnızca Metin) |
| Raster: dönüştürme ve sınırlar | Dönüştür, Kırp (yüzde veya piksel), Köşe Sabitleme, Doku sınırları, Örnekleme, Lens bozulması, Kamera sarsıntısı |
| Raster: renk ve ton | Renk düzeltme, Renk derecelendirme, Renk eğrileri, Renk uzayı dönüşümü, LUT, Kanal mikseri, İki tonlu, Ters çevir, Posterleştir, Eşik, Titreşim |
| Raster: bulanıklık, parıltı ve keskinleştirme | Gauss bulanıklığı, Yönlü bulanıklık, Radyal bulanıklık, Yakınlaştırma bulanıklığı, Bokeh bulanıklığı, Tilt-shift, Keskinleştir, Parıltı, Vinyet |
| Raster: aydınlatma | Lens parlaması, Anamorfik çizgiler, Yıldız patlaması, Halasyon, Işık ışınları, Işık sızıntıları, Işık taraması |
| Raster: zaman ve gürültü azaltma | Yankı, Zaman kaydırma, Video gürültü azaltma |
| Raster: anahtarlama, matlar ve önbellek | Opaklık, Kroma anahtarı, Luma anahtarı, Maske, Segment Anything 2, Saydam Dolgu, Alfa dış çizgisi, Alt gölge, Önbellek |
| Raster: stilize etme ve bükme | Kuwahara, Mozaik, Noktalar, Yarım ton, CRT, Gürültü, Renk sapması, Kenar algılama, Kabartma, Aşındır, Balıkgözü, Girdap, Şişkinlik, Dalga, Ayna, Kaleydoskop, Yer değiştirme haritası, Türbülanslı yer değiştirme, Bozulma |
| Ses | Önbellek, Kazanç, Pan, Perde, Gürültü azaltma (RNNoise / DeepFilterNet), 3 bantlı EQ, Filtre, Gürültü kapısı, Stereo genişlik, Tremolo, Bitcrusher, Koro, Kompresör, Sınırlayıcı, Yankı, Yakın çekim, Telefon mikrofonu, Eko, Bozulma, [Ses Değiştirme](integrations/local-ai.md#speech-and-voice) |

Renkli kenarlı bir hızlı yakınlaştırma için **Yakınlaştırma bulanıklığı** ekleyin ve **Renk ayrımı** değerini artırın. **Merkez** noktasını keskin kalması gereken yere taşıyın. Bir ışık kaynağından yansımalar eklemek için üzerine **Mercek parlaması** yerleştirin. **Anamorfik ışık çizgileri** ve **Yıldız parlaması** klipteki parlak alanları yakalar. En parlak vurguları yalıtmak için **Eşik** değerini artırın.

**Renk eğrileri** içinde bir kanal seçin ve noktaları dikey olarak sürükleyin. RGB ve ayrı renk kanalları beş sabit giriş düzeyine sahiptir. Üç ton eğrisi, renk çarkı etrafında altı noktaya sahiptir. Başka bir kanala geçtiğinizde her kanal kendi değişikliklerini korur. Tek tek noktaları canlandırın veya tüm düzeltmeyi yumuşatmak için **Karışım** kullanın.

**Deplasman Haritası** efektini başka bir kliple yönlendirmek için **Kaynak** öğesini zaman çizelgesindeki o klibin üzerine sürükleyin. Kırmızı yatay yer değiştirmeyi, yeşil ise dikey yer değiştirmeyi kontrol eder. Orta gri ve saydam alanlar görüntüyü yerinde bırakır. **Faz** yer değiştirme yönünü döndürür. Prosedürel haritaya dönmek için kaynağı temizleyin.

Üç değiştirici, yığında kendi üstlerindeki efektler de dâhil olmak üzere aynı klibin önceki karelerini kullanır. Bir klibin başlangıcında yalnızca mevcut kareleri kullanırlar.

- **Eko**, klibin önceki kopyalarını harmanlar. Kopyalar arasındaki mesafe için **Kare aralığı**, izin ne kadar hızlı solacağı için **Sönümleme** ayarını yapın.
- **Zaman kaydırma**, görüntü boyunca önceki kareleri tarar. **Açı** yönü kontrol eder ve **Kareler** gecikmeyi sınırlar.
- **Video gürültüsünü azaltma**, en fazla dört önceki kareyi hizalar ve her kare içindeki yakın pikselleri yumuşatır. Daha fazla ayrıntı korumak için **Eşik** değerini düşürün. Yalnızca uzamsal filtreleme için **Zamansal güç** değerini sıfıra ayarlayın. Masaüstü işleyici optik akış kullanır. Tarayıcı bir piksel içinde hareket arar.

Her ek kare bellek gerektirir. Bir yığın işleyicinin bütçesini aşarsa **Kareler** veya **Kopyalar** değerini düşürün ya da önceki efektleri **Önbellek** ile önceden işleyin.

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

Bir Paint klibi seçmek (**Ekle → Klip ekle… → Çizim** ile oluşturulur), Önizleme bölmesinin sol çubuğuna
vektör çizim araçları ekler:

| Araç | Kısayol | İşlem |
| --- | --- | --- |
| Kalem | <kbd>B</kbd> | Vektör darbeleri çizer (<kbd>[</kbd> / <kbd>]</kbd> fırça boyutunu ayarlar; renk örnekleri fırça dokusu seçer). |
| Dolgu | <kbd>F</kbd> | Kapalı alanları doldurur. |
| Silgi | <kbd>E</kbd> | Darbe parçalarını siler. |
| Noktaları ayarla | <kbd>Ctrl</kbd> basılı tutun | Mevcut darbelerdeki kontrol noktalarını yeniden şekillendirir. |
| Darbe Dönüştürme | <kbd>T</kbd> | Seçili darbeleri taşır, ölçeklendirir veya döndürür. |
| Soğan kabuğu | −1 / +1 | Kare kare animasyon için bitişik Paint karelerini üst üste bindirir. |
