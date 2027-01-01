# VEGAS Pro

Shrimply, Sony ve MAGIX VEGAS Pro projelerini (`.veg`) kaynak medyasıyla
birlikte içe aktarır. Projeyi Windows'tan taşıdıysanız, medya dosyalarını `.veg`
dosyasına göre aynı klasörlerde tutun. Medya yolları, MKV ve WebM işleme
hakkında bilgi için [Zaman Çizelgesi Değişimi](../interchange.md#media-handling)
bölümüne bakın.

## İçe Aktar

Aşağıdaki tablodan yalnızca **Destekleniyor** ve **Yaklaşık** satırları
dönüştürülür; diğer her şey atlanır. Bir projenin dönüştürülebilmesi için en az
bir desteklenen dosya tabanlı olay içermesi gerekir.

| VEGAS Pro özelliği | Durum | Sonuç |
| --- | --- | --- |
| Tuval boyutu ve kare hızı | Destekleniyor | VEGAS proje ayarlarından alınır; olay sınırları proje kare ızgarasına hizalanır. |
| Video ve ses izleri | Destekleniyor | İz sırası ve iz sessize alma durumları korunur. |
| Tek bir izde çakışan olaylar | Yaklaşık | Bitişik izlere yerleştirilir. |
| Dosya tabanlı video, ses ve hareketsiz görüntü olayları | Destekleniyor | Kesmeler, kırpmalar, etkin çekimler (takes) ve olay grupları aktarılır; gruplanmış surround kanallar tek bir ses klibini paylaşır. |
| Oynatma hızı ve ters çevrilmiş alt klipler | Yaklaşık | Dönüştürülür; zamanlaması değiştirilmiş ve ters çevrilmiş alt klip sınırlarını özgün zaman çizelgesiyle doğrulayın. |
| Olay opaklığı, kazanç ve kenar geçişleri | Yaklaşık | Dönüştürülür; seviyeleri ve geçiş eğrilerini özgün miks ile karşılaştırın. |
| İşaretçiler ve bölgeler | Yaklaşık | Metni ve aralığı koruyan zaman çizelgesi yorumlarına dönüşür. |
| Başlıklar, oluşturulan medya ve iç içe `.veg` projeleri | İçe aktarılmaz | Atlanır; dönüştürmeden önce bunları VEGAS'ta medya dosyalarına işleyin. |
| Pan/kırpma, iz hareketi, efektler, döngüler, zarflar ve mikser yönlendirmesi | İçe aktarılmaz | Atlanır; yoğun efekt içeren olayları dönüştürmeden önce VEGAS'ta işleyin. |

## Dışa Aktar

Shrimply yerel `.veg` projeleri dışa aktarmaz. Bir Shrimply zaman çizelgesini
VEGAS Pro'ya aktarmak için [Final Cut Pro 7 XML](premiere.md) (`.xml`) veya
[CMX 3600 EDL](edl.md) (`.edl`) dışa aktarın ya da [Dışa Aktar](../export.md)
üzerinden ara medya işleyin.
