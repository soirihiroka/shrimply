# Kdenlive

Shrimply, Kdenlive proje dosyalarını (`.kdenlive`, MLT XML) içe ve dışa
aktarır. İçe aktarma özgün medya yollarını kullanır ve proxy dosyalarını yok
sayar; dışa aktarma ise yerel medya dosyalarınıza başvuran bağımsız bir
`.kdenlive` projesi yazar. Medya yolları, MKV ve WebM işleme hakkında bilgi için
[Zaman Çizelgesi Değişimi](../interchange.md#media-handling) bölümüne bakın.

Yalnızca **Desteklenen** ve **Yaklaşık** satırları aktarılır; diğer her şey
atlanır.

## Proje ve zaman çizelgesi

| Kdenlive özelliği | İçe Aktar | Dışa Aktar | Notlar |
| --- | --- | --- | --- |
| Kare hızı ve tuval boyutu | Desteklenen | Desteklenen | MLT `<profile>` öğesinden okunur ve yazılır. |
| Piksel en-boy oranı, tarama modu, renk üst verileri, profil adı ve ses ayarları | İçe aktarılmaz | Dışa aktarılmaz | Shrimply içe aktarmada kendi varsayılanlarını korur, dışa aktarmada ise aşamalı kare piksel 709 üst verileri yazar. |
| Proje adı | Yaklaşık | Desteklenen | İçe aktarma `.kdenlive` dosya adını kullanır; dışa aktarma Shrimply proje adını ana sekans traktörüne yazar. |
| Video ve ses izi sırası | Desteklenen | Desteklenen | Siyah izler ve zaman çizelgesi önizleme izleri içe aktarmada yok sayılır; dışa aktarma standart bir `black_track` ile ses ve video izi traktörleri oluşturur. |
| İz etkinleştirme durumu | Desteklenen | Desteklenen | MLT'nin `hide` özniteliğine (`audio`, `video` veya `both`) eşlenir. |
| İz ses kazancı | Yaklaşık | Desteklenen | Sabit iz `volume` / `gain` filtreleri doğrudan Shrimply ses izi kazancına eşlenir. |
| Boşluklar, klip konumları, giriş/çıkış kırpmaları ve kaynak süreleri | Desteklenen | Desteklenen | Konumlar, `<blank>` boşlukları ve kapsayıcı MLT `in`/`out` kırpmaları proje kare hızını izler. |
| Tek bir Kdenlive izinin her iki şeridi | Yaklaşık | Dışa aktarılmaz | İçe aktarmada boş olmayan her şerit kendi izine dönüşür ve şerit miksleri atılır. |
| İç içe sekanslar | Yaklaşık | Yaklaşık | Kullanılan iç içe sekanslar içe aktarmada katlanmış sekanslara, dışa aktarmada `main_bin` içinde iç içe `<tractor>` sekanslarına dönüşür. |
| Miksler, çapraz geçişler, silme (wipe) geçişleri ve kompozisyonlar | İçe aktarılmaz | Dışa aktarılmaz | İz düzeyindeki miksler ve kompozisyonlar atlanır; klip kenar geçişleri desteklenir (aşağıdaki Video/Ses efektlerine bakın). |
| Zaman çizelgesi kılavuzları ve klip işaretçileri | Yaklaşık | Yaklaşık | Sekans kılavuzları ve kategori renkleri zaman çizelgesi yorumlarına eşlenir; klip işaretçileri `kdenlive:markers` üzerinden eklenir. Nokta kılavuzları içe aktarmada tek kare kullanır. |
| Klip grupları, bölgeler, notlar, depo klasörleri, küçük resimler ve kullanılmayan depo klipleri | İçe aktarılmaz | Dışa aktarılmaz | Atılır. |

## Medya ve oluşturucular

| Kdenlive kaynağı | İçe Aktar | Dışa Aktar | Notlar |
| --- | --- | --- | --- |
| Video ve ses dosyaları | Desteklenen | Desteklenen | Seçili video/ses akışını (`vstream`/`astream`) ve devre dışı klip durumunu korur. |
| JPEG, PNG, WebP, BMP, TIFF, GIF, SVG ve PDF | Desteklenen | Desteklenen | Görüntü olarak içe aktarılır (PDF için ilk sayfa); yerel `avformat` üreticileri olarak dışa aktarılır. |
| Krita ve PSD katmanlı görüntüleri | Desteklenen | Desteklenen | Katmanlar en yakın komşu ölçeklemesiyle içe aktarılır. |
| Sabit hız, ters oynatma ve perde (pitch) koruması | Desteklenen | Desteklenen | MLT `timewarp` (`warp_speed`, `warp_resource`, `warp_pitch`) üzerinden aktarılır. Kare dondurmalar MLT `freeze` filtresiyle dışa aktarılır. |
| Değişken hız (zaman yeniden eşleme) | İçe aktarılmaz | Dışa aktarılmaz | Hız rampaları atlanır; hız rampaları için `.fcpxml` kullanın. |
| Kaynak boyutları, akış seçimi ve medya döndürme | Desteklenen | Desteklenen | Akış seçimi her iki yönde aktarılır; EXIF/kapsayıcı döndürmesi içe aktarmada okunur. |
| Proxy dosyaları | Yaklaşık | Dışa aktarılmaz | İçe aktarma her zaman özgün dosya yolunu kullanır ve proxy'leri yok sayar. |
| Düz renk | Desteklenen | Desteklenen | Alfa dahil MLT `color` üreticisi üzerinden aktarılır. |
| Renk çubukları | Yaklaşık | Yaklaşık | `frei0r.test_pat_B` ile Shrimply'nin Test Deseni arasında eşlenir. |
| Beyaz gürültü | Yaklaşık | Yaklaşık | MLT `noise` ile Shrimply'nin Beyaz Gürültü oluşturucusu arasında eşlenir. |
| Bip sesi dahil sayaç | Yaklaşık | Dışa aktarılmaz | Animasyonlu metin ve tek karelik 1 kHz sinüs klipleri olarak içe aktarılır. |
| Başlık klipleri (`kdenlivetitle`) | İçe aktarılmaz | Yaklaşık | Dışa aktarma, Shrimply metin kliplerini yazı tipi, boyut, renk, kalın/italik ve hizalama ile `kdenlivetitle` XML (`QGraphicsTextItem`) olarak yazar. |
| Görüntü dizileri, slayt gösterileri ve eksik medya yer tutucuları | İçe aktarılmaz | Dışa aktarılmaz | İçe aktarmada yeniden bağlama için eksik medya yolları korunur. |

Kdenlive projelerindeki renk çubukları, beyaz gürültü ve sayaç klipleri
genellikle projenin yanında ayrı `.mlt` dosyalarında saklanır; içe aktarma
sırasında bu dosyaların okunabilir olması gerekir.

## Video efektleri

İçe aktarmada yalnızca zaman çizelgesindeki bir klipte etkinleştirilmiş efektler
içe aktarılır (depo klibindeki, izdeki veya sekanstaki efektler atlanır).

| Kdenlive efekti | İçe Aktar | Dışa Aktar | Notlar |
| --- | --- | --- | --- |
| Dönüştür (`qtblend`) | Yaklaşık | Yaklaşık | Konum, ölçek, döndürme, opaklık ve anahtar kareler her iki yönde aktarılır (tekdüze olmayan ölçekleme dahil). Yığılmış dönüştürmeler içe aktarmada birleştirilir. |
| Karıştırma modları (`qtblend`) | Desteklenen | Desteklenen | Normal, Add, Multiply, Screen, Overlay, Darken, Lighten, Color Dodge, Color Burn, Hard Light, Soft Light, Difference ve Exclusion yerel olarak eşlenir. Tanınmayan modlar Normal olur. |
| Kırpma (`qtcrop`) | Yaklaşık | Yaklaşık | Animasyonlu dikdörtgen kırpma her iki yönde aktarılır. Yuvarlatılmış, dairesel veya renkli dolgu içe aktarmada düz bir dikdörtgene dönüşür. |
| Gauss, kutu ve yönlü bulanıklık | Yaklaşık | Yaklaşık | `avfilter.gblur` RGB/Alfa/RGBA düzlemlerini ve anahtar kareleri korur; `avfilter.dblur` yarıçapı ve açıyı korur; kutu bulanıklığı içe aktarmada Gauss bulanıklığı ile yaklaştırılır. |
| Chroma key ve luma key | Yaklaşık | Yaklaşık | `chroma` (anahtar rengi, benzerlik) ve `frei0r.lumakey` (eşik, yumuşaklık, ters çevirme) anahtar karelerle aktarılır. |
| Lift / gamma / gain ve beyaz dengesi | Desteklenen | Desteklenen | Kanal başına RGB `lift_gamma_gain` ve `frei0r.colgate` Kelvin sıcaklığı anahtar karelerle Shrimply Renk Derecelendirme'ye (Color Grading) eşlenir. |
| Doygunluk, ton kaydırma, parlaklık, kontrast ve `avfilter.eq` | Desteklenen | Desteklenen | Anahtar karelerle Renk Düzeltme'ye (Color Correction) eşlenir (`avfilter.eq`, `frei0r.hueshift0r`, `brightness`). |
| 3B LUT (`avfilter.lut3d`) | Desteklenen | Desteklenen | LUT dosya yolunu doğrudan aktarır. |
| Ters çevirme, yansıtma / çevirme, pikselleştirme, vinyet, keskinleştirme, duoton, posterleştirme, eşik, parıltı (glow), kabartma, kenar algılama, kaleydoskop, mercek bozulması, kromatik sapma, glitch, gürültü / gren, titreme (dithering) | Yaklaşık | Yaklaşık | Desteklenen yerlerde animasyonlu parametrelerle eşleşen MLT/`frei0r`/`avfilter` efektlerine eşlenir. |
| Siyahtan açılma veya siyaha kararma | Desteklenen | Desteklenen | Klip giriş ve çıkış geçişlerine (`fade_from_black`, `fade_to_black`) eşlenir. |
| Seçici renk düzeltme, radyal/yakınlaştırma bulanıklığı, alt gölge ve diğer video efektleri | İçe aktarılmaz | Dışa aktarılmaz | Atlanır. |

## Efekt maskeleri

| Kdenlive maskesi | İçe Aktar | Dışa Aktar | Notlar |
| --- | --- | --- | --- |
| Dikdörtgen ve elips Alfa Şekilleri (`mask_start-frei0r.alphaspot`) | Yaklaşık | Yaklaşık | Yukarıda listelenen tüm desteklenen raster video değiştiricileri için konum, boyut, döndürme, yumuşatma, ters çevirme ve anahtar kareleri aktarır. |
| Diğer maske şekilleri, modları, iç içe gruplar veya desteklenmeyen efektler içeren gruplar | İçe aktarılmaz | Dışa aktarılmaz | Atlanır. |

## Ses efektleri

| Kdenlive ses özelliği | İçe Aktar | Dışa Aktar | Notlar |
| --- | --- | --- | --- |
| Klip sesi açılma ve kısılma geçişleri | Desteklenen | Desteklenen | Klip ses geçişlerine (`fadein`, `fadeout`) eşlenir. |
| Sabit kazanç ve animasyonlu ses düzeyi | Desteklenen | Desteklenen | Anahtar karelerle desibel Kazanç (Gain) değiştiricisine (`volume`) eşlenir. |
| İz ses düzeyi / kazancı | Yaklaşık | Desteklenen | Sabit iz kazancı iz `<filter mlt_service="volume">` öğesine eşlenir. |
| Pan / denge, alçak geçiren / yüksek geçiren filtre, perde kaydırma, 3 bant EQ, kompresör, sınırlayıcı, gürültü kapısı, eko, koro, tremolo, ses yüksekliği (loudness) normalleştirme | Yaklaşık | Yaklaşık | Anahtar karelerle `panner`, `avfilter.lowpass`, `avfilter.highpass`, `rbpitch`, `ladspa.1197`, `avfilter.acompressor`, `avfilter.alimiter`, `avfilter.agate`, `avfilter.aecho`, `avfilter.chorus`, `avfilter.tremolo` ve `loudness` efektlerine eşlenir. |
| Yankı, bozulma ve diğer tüm ses efektleri | İçe aktarılmaz | Dışa aktarılmaz | Atlanır. |

## Altyazılar

| Kdenlive altyazı özelliği | İçe Aktar | Dışa Aktar | Notlar |
| --- | --- | --- | --- |
| Etkin sekanstaki altyazılar (ASS) | Yaklaşık | Dışa aktarılmaz | İçe aktarmada zamanlama, metin, satır sonları ve bölünemez boşluklar altta ortalanmış varsayılan stille aktarılır; gizli izler devre dışı kalır. Dışa aktarmak için [Dışa Aktar](../export.md#captions-and-plain-text) üzerinden bağımsız ASS altyazıları kaydedin. |
| İç içe sekanslardaki altyazılar ve diğer altyazı biçimleri | İçe aktarılmaz | Dışa aktarılmaz | Atlanır. |

## İçe aktarma ne zaman durur

Proje yapısı geçersizse veya desteklenen bir efekt ya da gerektirdiği ek bir
dosya bozuksa içe aktarma hiçbir şey yazmaz. Buna bozuk bir proje dosyası,
eksik kare hızı veya zaman çizelgesi, desteklenen bir efektten gelen hatalı
değerler ve okunamayan bir PDF, katmanlı görüntü, altyazı dosyası veya
oluşturucu dosyası dahildir.
