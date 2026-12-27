# CMX 3600 EDL

Shrimply, geleneksel uyarlama (conform) ve renk iş akışları için CMX 3600
Kurgu Karar Listeleri (`.edl`) dışa aktarır. Shrimply `.edl` dosyalarını içe
aktarmaz. Yerel medya yolu gereksinimleri için
[Zaman Çizelgesi Değişimi](../interchange.md#media-handling) bölümüne bakın.

## Dışa Aktar

**Dışa aktar → Dosya türü** altında **CMX 3600 EDL (`.edl`)** seçeneğini
seçin. Yerel medyalı tek bir etkin video izi, en fazla 999 olay ve 23,976, 24,
25, 29,97 veya 30 fps kare hızı (24 saat altında drop olmayan zaman kodu)
gerektirir.

| Shrimply özelliği | Durum | EDL içeriği |
| --- | --- | --- |
| Tek etkin video izi | Desteklenen | Sıralı olay numaralarına (`001`–`999`) sahip bir video izi (`V`). Birden fazla iz veya ses izleri reddedilir — bunun yerine `.xml`, `.fcpxml`, `.kdenlive` veya `.otio` kullanın. |
| Kesmeler, boşluklar ve kaynak kırpmaları | Desteklenen | Kaynak giriş/çıkış ve kayıt giriş/çıkış zaman kodları ile `* FROM CLIP NAME:` ve `* FROM CLIP:` dosya URL yorumları. |
| Kesme erimeleri | Yaklaşık | Birbirine değen klipler arasındaki geçişler kare süresiyle erime (`D`) kurgu kodları olarak dışa aktarılır. |
| Sabit ileri hız | Yaklaşık | 1× dışındaki sabit ileri hızlar `M2` hareket belleği girişleri olarak dışa aktarılır. Ters oynatma, kare dondurma ve değişken hız rampaları reddedilir. |
| Zaman çizelgesi yorumları ve klip işaretçileri | Yaklaşık | Zaman kodu, renk adı ve metinle `* LOC:` yorumları olarak dışa aktarılır. |
| Devre dışı izler veya klipler | Dışa aktarılmaz | Atlanır. |
| Ses izleri, alternatif akışlar, dönüştürmeler, opaklık, efektler, oluşturucular, başlıklar, altyazılar ve katlanmış sekanslar | Dışa aktarılmaz | Atlanır (veya alternatif akışlar için reddedilir); daha zengin zaman çizelgeleri için `.fcpxml`, `.xml`, `.kdenlive` veya `.otio` kullanın. |
