# Kdenlive

Bir `.kdenlive` dosyasını açmak, etkin zaman çizelgesini yeni bir Shrimply
projesine dönüştürür. Bu tek yönlü bir dönüştürmedir. İçe aktarma, özgün medya
yollarını kullanır ve proxy dosyalarını yok sayar. MKV ve WebM işleme hakkında
bilgi için [İçe Aktar](../import.md#media-handling-on-import) sayfasına bakın.

Yalnızca aşağıdaki **Desteklenen** ve **Yaklaşık** satırları dönüştürülür;
diğer her şey atlanır.

## Proje ve zaman çizelgesi

| Kdenlive özelliği | Durum | Ne elde edersiniz |
| --- | --- | --- |
| Kare hızı ve tuval boyutu | Desteklenen | Proje profilinden alınır. |
| Piksel en-boy oranı, tarama modu, renk üst verileri, profil adı ve ses ayarları | İçe aktarılmaz | Shrimply kendi varsayılanlarını korur. |
| Proje adı | Yaklaşık | `.kdenlive` dosya adı kullanılır. Kdenlive proje başlığı yok sayılır. |
| Video ve ses izi sırası | Desteklenen | Siyah izler ve zaman çizelgesi önizleme izleri atılır. |
| İz etkinleştirme durumu | Desteklenen | Kdenlive'ın gizleme ayarı (ses, video veya her ikisi), izin açık/kapalı durumuna dönüşür. |
| İz adları, kilitleri, yüksekliği, daraltma, hedefleme ve iz efektleri | İçe aktarılmaz | Atılır. |
| Boşluklar, klip konumları, giriş/çıkış kırpmaları ve kaynak süreleri | Desteklenen | Konumlar, boşluklar ve kırpmalar proje kare hızını izler. |
| Tek bir Kdenlive izinin her iki şeridi | Yaklaşık | Boş olmayan her şerit kendi izine dönüşür. Şeritler arasındaki miksler atılır. |
| İç içe sekanslar | Yaklaşık | Zaman çizelgesinde kullanılan sekanslar katlanmış sekanslara dönüşür. Kullanılmayan depo (bin) sekansları ve iç içe sekanslardaki altyazılar dışarıda bırakılır. |
| Miksler, çapraz geçişler, silme (wipe) geçişleri ve kompozisyonlar | İçe aktarılmaz | Atılır. |
| Zaman çizelgesi işaretçileri ve klip işaretçileri | Yaklaşık | Metinleriyle birlikte yorumlara dönüşür. Aralık uzunluğu korunur. Nokta işaretçileri tek karelik yorumlara dönüşür. Klip işaretçileri, ters oynatma dahil o kopyanın kırpmalarını ve hızını izler. İç içe bir sekanstaki işaretçiler etkin zaman çizelgesinde görünür. Çakışan yorumlar ayrı izlere yerleştirilir. Hem ses hem video içeren bir klip tek bir yorum üretir. Kategori renkleri Shrimply'nin paletini kullanır. Kaynak klibi daha sonra düzenlerseniz yorumlar hareket etmez. |
| Klip grupları, bölgeler, notlar, depo klasörleri, küçük resimler ve kullanılmayan depo klipleri | İçe aktarılmaz | Atılır. |
| Önizleme kılavuzları ve düzenleyici arayüz durumu | İçe aktarılmaz | Atılır. |

## Medya ve oluşturucular

| Kdenlive kaynağı | Durum | Ne elde edersiniz |
| --- | --- | --- |
| Video ve ses dosyaları | Desteklenen | Seçili video veya ses akışıyla içe aktarılır. Oynatma yine de Shrimply'nin medya desteğine bağlıdır. |
| JPEG, PNG, WebP, BMP, TIFF, GIF, SVG ve PDF | Desteklenen | Görüntü olarak içe aktarılır. PDF yalnızca ilk sayfasını kullanır. |
| Krita ve PSD katmanlı görüntüleri | Desteklenen | Katmanlar içe aktarılır. Ölçekleme en yakın komşu (nearest-neighbor) yöntemini kullanır. |
| Sabit hız, ters oynatma ve perde (pitch) koruması | Desteklenen | Ters kırpmalar dahil hız, ters oynatma ve perde kilidi aktarılır. |
| Değişken hız (zaman yeniden eşleme) | İçe aktarılmaz | Hız rampaları dışarıda bırakılır. |
| Kaynak boyutları, akış seçimi ve medya döndürme | Desteklenen | Dosya bunları kaydettiyse içe aktarılır. |
| Proxy dosyaları | Yaklaşık | Özgün dosya kullanılır. Proxy yok sayılır. |
| Düz renk | Desteklenen | Saydamlık dahil düz bir arka plan olarak içe aktarılır. |
| Renk çubukları | Yaklaşık | Shrimply'nin statik Test Deseni olarak içe aktarılır. Kdenlive'ın çubuk stilleri eşleşmediği için seçilen stil atılır. |
| Beyaz gürültü | Yaklaşık | Shrimply beyaz gürültü videosu ve sesi olarak içe aktarılır. Gürültü deseni ve stereo görüntü yeniden oluşturulmaz ve kırpılmış bir başlangıç kayabilir. |
| Bip sesi dahil sayaç | Yaklaşık | Yön, metin stili, drop-frame sayımı, kırpmalar ve gri arka plan animasyonlu metne dönüşür. Bip tonları ayrı, tek karelik 1 kHz sinüs kliplerine dönüşür. Yazı tipi farklılık gösterebilir. Saat arka planının halkaları, artı işareti ve tarama çizgisi dışarıda bırakılır. |
| Diğer oluşturucular ve oynatma listeleri | İçe aktarılmaz | Shrimply'nin oynatamayabileceği medya yolları olarak bırakılır. |
| Başlık klipleri ve başlık şablonları | İçe aktarılmaz | Dışarıda bırakılır. |
| Görüntü dizileri ve slayt gösterileri | İçe aktarılmaz | Slayt gösterisi zamanlaması dışarıda bırakılır. |
| Eksik medya yer tutucuları | İçe aktarılmaz | Eksik olarak kalır. Shrimply kayıtlı yolu korur. |

Renk çubukları, beyaz gürültü ve sayaç klipleri genellikle projenin yanında
ayrı `.mlt` dosyalarında saklanır. İçe aktarma sırasında bu dosyaların
okunabilir olması gerekir. Dönüştürmeden sonra Shrimply öğesi artık
oluşturucu dosyasına ihtiyaç duymaz.

## Video efektleri

Yalnızca zaman çizelgesindeki bir klipte etkinleştirilmiş efektler içe aktarılır.
Depo klibindeki, izdeki veya sekanstaki efektler atlanır.

| Kdenlive efekti | Durum | Ne elde edersiniz |
| --- | --- | --- |
| Dönüştür (Transform) | Yaklaşık | Konum, ölçek, döndürme, dayanak noktası, opaklık ve bunların anahtar kareleri, tekdüze olmayan ölçekleme dahil aktarılır. Yığılmış dönüştürmeler birleştirilir. Eğme (shear) ve bir yığının ortasındaki kırpma sapma gösterebilir. |
| Normal ve Ekran (Screen) karıştırma modları | Desteklenen | Diğer karıştırma modları Normal olur. |
| Kırpma (Crop) | Yaklaşık | Animasyonlu dikdörtgen kırpma aktarılır. Yuvarlatılmış, dairesel veya renkli dolgu düz bir dikdörtgene dönüşür. Döndürmeden sonraki kırpma, döndürülmemiş kaynağı izleyebilir. |
| Gauss bulanıklığı | Yaklaşık | Yalnızca rengi veya yalnızca alfayı bulanıklaştırma korunur. Diğer herhangi bir kanal seçimi tüm görüntüyü bulanıklaştırır. |
| Renk anahtarlama (Chroma key) | Yaklaşık | Anahtar rengi ve varyans (animasyon dahil Shrimply'nin benzerlik değerine eşlenir) aktarılır. Animasyonlu bir anahtar rengi tek bir renge dönüşür. Diğer anahtarlama ayarları Shrimply'nin varsayılanlarını kullanır. |
| Doygunluk | Desteklenen | Animasyon dahil renk düzeltme olarak içe aktarılır. |
| Ton kaydırma | Desteklenen | Animasyon dahil renk düzeltme olarak içe aktarılır. |
| Lift / gamma / gain | Yaklaşık | Kırmızı kanal parlaklık, gama ve değer olur. Kanallar arasındaki farklar atılır. |
| Siyahtan açılma veya siyaha kararma | Desteklenen | Klip açılma (fade in) veya kararma (fade out) efekti olarak içe aktarılır. |
| Seçici renk düzeltme | İçe aktarılmaz | Atılır. |
| Diğer tüm video efektleri | İçe aktarılmaz | Atılır. |

## Efekt maskeleri

| Kdenlive maskesi | Durum | Ne elde edersiniz |
| --- | --- | --- |
| Dikdörtgen ve elips Alfa Şekilleri | Yaklaşık | Kırpma, Gauss Bulanıklığı, Renk Anahtarlama, Doygunluk, Ton Kaydırma ve Lift / Gamma / Gain efektlerini kapsar. Maske, gruptaki her değiştiriciye uygulanır. |
| Diğer maske şekilleri, modları, iç içe gruplar veya diğer efektleri içeren gruplar | İçe aktarılmaz | Maske ve gruplanmış efektler dışarıda bırakılır. |

## Ses efektleri

| Kdenlive ses özelliği | Durum | Ne elde edersiniz |
| --- | --- | --- |
| Klip sesi açılma ve kısılma geçişleri | Desteklenen | Ses geçişleri (fade) olarak içe aktarılır. |
| Sabit kazanç | Desteklenen | Desibel cinsinden bir Kazanç (Gain) değiştiricisi olarak içe aktarılır. |
| Animasyonlu ses düzeyi | Desteklenen | Düzey anahtar kareleri bir Kazanç (Gain) değiştiricisine dönüşür. |
| Diğer tüm ses efektleri | İçe aktarılmaz | Atılır. |
| İz ses efektleri ve miksleme | İçe aktarılmaz | Dışarıda bırakılır. Yalnızca klip üzerindeki efektler içe aktarılır. |

## Altyazılar

| Kdenlive altyazı özelliği | Durum | Ne elde edersiniz |
| --- | --- | --- |
| Etkin sekanstaki altyazılar (ASS) | Yaklaşık | Zamanlama, metin, satır sonları ve bölünemez boşluklar aktarılır. |
| Gizli altyazılar | Desteklenen | Gizli bir altyazı izi devre dışı kalır. |
| Yazı tipleri, dış hatlar, konum ve diğer stiller | Yaklaşık | Alt kısımda ortalanmış tek bir altyazı ile değiştirilir. |
| İç içe sekanslardaki altyazılar ve diğer altyazı biçimleri | İçe aktarılmaz | Dışarıda bırakılır. |

## İçe aktarma ne zaman durur

Proje yapısı geçersizse veya desteklenen bir efekt ya da gerektirdiği ek bir
dosya bozuksa içe aktarma hiçbir şey yazmaz. Buna bozuk bir proje dosyası,
eksik kare hızı veya zaman çizelgesi, desteklenen bir efektten gelen hatalı
değerler ve okunamayan bir PDF, katmanlı görüntü, altyazı dosyası veya
oluşturucu dosyası dahildir.

Eksik MKV ve WebM kaynakları içe aktarmayı durdurur. Diğer eksik medyalar içe
aktarma sırasında çevrimdışı kalabilir ve oynatma sırasında eksik olarak
görünür.
