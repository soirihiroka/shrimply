# Geçişler

Girişler (intro) ve çıkışlar (outro) tek bir klibin başını veya sonunu (alt izler ya da saydamlık
üzerinde de dahil) canlandırır. Kesme geçişleri aynı izdeki bitişik iki klibi birbirine
bağlar.

![Giriş veya çıkış için üst köşeyi içe doğru sürükleyin. Klipler arasına geçiş eklemek için kesmenin üstüne tıklayın.](../img/editor-transitions.svg)

## Zaman çizelgesi tutamaçları ve hareketleri

İşaretçiyi bir klibin üst kenarı boyunca hareket ettirin. Köşelerde ve iki klibin
birleştiği yerde bir artı işareti görünür.

1. Giriş için sol üst köşeden, çıkış için sağ üst köşeden içe doğru sürükleyin.
   Süreyi ayarlamak için tutamacı sürükleyin.
2. Kesme geçişi eklemek için iki klibin birleştiği kesmenin üst kısmına tıklayın.
   Önce o kesmedeki tüm giriş veya çıkışları kaldırın. Boş bir kesmede çıkış için sola,
   giriş için sağa sürükleyin.
3. Geçişi kesmenin her iki yanında eşit olarak yeniden boyutlandırmak için dış tutamaçlardan birini sürükleyin.
   Kesme noktasını taşımak için tutamaçlar arasındaki üst kenarı sürükleyin.
4. Geçişi incelemek için tutamaçların altındaki gölgeli alana tıklayın.
   Yalıtılmış bir A/B önizlemesi oynatmak için Denetçide **Kaynak** bölümünü açın (A ve B kartları,
   fırça darbesi tekrarı, metin dönüşümü veya ses A/B ölçerlerini gösterir).
5. Bir geçişi kaldırmak için tutamacını süre sıfıra ulaşana kadar klip kenarına veya kesmeye
   geri sürükleyin. Bir geçiş seçiliyken <kbd>Delete</kbd>,
   <kbd>Backspace</kbd> veya <kbd>D</kbd> tuşlarına basmayın; çünkü silme kısayolları
   klibin kendisini kaldırır.

## Bağlı ve bağımsız hareket kesmeleri

Altı görsel kesme geçişi (Hızlı Pan, Sert Yakınlaştırma, Dönüş, Sekmeli İtme, Çevirme ve
Glitch), Denetçide **Bağlı** anahtarı sunan hareket ön ayarlarıdır:

- Bağlı açıkken (varsayılan), çıkan ve giren klipler uyumlu hareketi
  ve eğrileri paylaşır.
- Çıkan ve giren kliplere farklı hareket ön ayarları ve eğriler vermek için Bağlı seçeneğini
  kapatın (örneğin çıkan klibi döndürerek çıkarırken giren klibi sekerek içeri
  alabilirsiniz).
- Bağlı kapalıyken Çıkan ve Giren menüleri yalnızca bu altı hareket ön ayarını listeler.
  Çapraz Solma veya Silme gibi standart karışımlara dönmek için Bağlı seçeneğini yeniden açın.

## Görsel girişler ve çıkışlar

Girişler ve çıkışlar, 3D (`OBJ` ve Gaussian Splatting), altyazı ve yorum öğeleri hariç tüm görsel
kliplerde kullanılabilir. Klibin her iki ucu kendi ayarlarını ayrı
tutar.

| Klipler | Kullanılabilir türler | Notlar |
| --- | --- | --- |
| Tüm görsel klipler | Solma, Kayma, Kayma + Solma, Kırbaç, Düşüş, Yükseliş, Pop, Yakınlaştır + Bulanıklaştır, TV Aç / TV Kapat, Çevirme, Glitch, Silme, İris, Saat Silmesi, Yakınlaştırma, Dönüş, Bulanıklaştırma, Pikselleştirme, Çözülme, Üçgen Katlama, Origami, Çizgi Silmesi, Izgara | Pop ve Düşüş yay veya sekme ekler; Kırbaç yönlü bulanıklık ekler; Yakınlaştır + Bulanıklaştır bir odak noktası seçer; Izgara daireler, kareler, baklavalar veya altıgenlerle açar (tüm hücreleri aynı anda canlandırmak için Yön gücünü %0 yapın). |
| Metin klipleri | Dönüşüm (Morph) | Harf harf veya kelime kelime canlandırır. |
| Paint klipleri | Çizim | Darbe çakışması, uzunluk zamanlaması ve dolgu açma seçenekleriyle fırça darbelerini yeniden oynatır. |
| Vektör klipler (Metin, Şekil, Paint, SVG, vektörleştirilmiş Görüntü) | Yaz / Silerek Yaz, Oluştur, Yüzey Birleştirme, Birleşme, Kontur Akımı, Yumuşak Kırılma, Morfolojik Çözünme, Canlı Dolgu, Ters Difüzyon / Difüzyon | Yollar arasında Sıralı veya Eşzamanlı sıralama seçin. |

## Kesme geçişleri ve ses solmaları

| Kategori | Türler |
| --- | --- |
| Görsel: standart | Çapraz Solma, Renkten Solma, Silme, Dönüşüm (Morph), İris, Saat Silmesi, Çözülme, Kayma, İtme, Yakınlaştırma |
| Görsel: hareket ön ayarları | Hızlı Pan (yön, hareket bulanıklığı), Sert Yakınlaştırma (güç), Dönüş (açı), Sekmeli İtme (yön), Çevirme (perspektif), Glitch (güç) |
| Ses: giriş ve çıkış | Seçilebilir ara değer eğrili solma |
| Ses: kesme geçişi | Eşit Güç veya Doğrusal |
