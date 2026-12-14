# Dudak Senkronizasyonu

`mouth()`, [Rhubarb Lip Sync](https://github.com/DanielSWolf/rhubarb-lip-sync#mouth-shapes)
şekillerini kullanarak bir karakterin ağzını konuşmayla eşleştirir.

## İfadelerde ağız şekillerini kullanma

`mouth()` geçerli zamandaki ana miksi kullanır. `mouth([1])` 1 numaralı ses izini
kullanır. `mouth([0, 2])` ise bu izleri kullanır.

Sonuç şu şekillerden biridir:

| Şekil | Örnek | Kullanım |
| --- | --- | --- |
| `A` | <img src="../img/rhubarb/lisa-A.svg" alt="Kapalı dudaklı Rhubarb A ağız şekli" width="140"> | M, B ve P sesleri için kapalı ağız. |
| `B` | <img src="../img/rhubarb/lisa-B.svg" alt="Sıkılmış dişli Rhubarb B ağız şekli" width="140"> | Çoğu ünsüz ve “ii” gibi sesler için kullanılan, dişlerin sıkıldığı hafif açık ağız. |
| `C` | <img src="../img/rhubarb/lisa-C.svg" alt="Orta derecede açık Rhubarb C ağız şekli" width="140"> | “e” ve “ae” gibi ünlüler için açık ağız. |
| `D` | <img src="../img/rhubarb/lisa-D.svg" alt="Geniş açık Rhubarb D ağız şekli" width="140"> | “aa” gibi ünlüler için geniş açık ağız. |
| `E` | <img src="../img/rhubarb/lisa-E.svg" alt="Hafif yuvarlatılmış Rhubarb E ağız şekli" width="140"> | “o” ve “ö” gibi sesler için hafif yuvarlatılmış ağız. |
| `F` | <img src="../img/rhubarb/lisa-F.svg" alt="Büzülmüş dudaklı Rhubarb F ağız şekli" width="140"> | “u”, “ş” ve “v/y” gibi sesler için büzülmüş dudaklar. |
| `G` | <img src="../img/rhubarb/lisa-G.svg" alt="Üst dişlerin alt dudağa değdiği Rhubarb G ağız şekli" width="140"> | F ve V sesleri için alt dudağa değen üst dişler. |
| `H` | <img src="../img/rhubarb/lisa-H.svg" alt="Dilin üst dişlerin arkasında olduğu Rhubarb H ağız şekli" width="140"> | Uzun L sesleri için üst dişlerin arkasına kaldırılmış dil. |
| `X` | <img src="../img/rhubarb/lisa-X.svg" alt="Gevşek kapalı dudaklı Rhubarb X ağız şekli" width="140"> | Konuşmadaki duraklamalar için kullanılan gevşek bekleme konumu. |

`A` ile `F` arası temel şekillerdir. `G`, `H` ve `X`, karakter çizimi bunları
desteklediğinde animasyonu iyileştirebilen genişletilmiş şekillerdir.

Ağız şeklini bir özellik değeriyle eşlemek için `match` kullanın. `_` durumu
kalan şekilleri kapsar.

```ebi
match mouth() {
    case "A" { return 0 }
    case "B" { return 1 }
    case _ { return 2 }
}
```

Önizleme hâlâ analiz edilirken `mouth()` yüklendiğini bildirir. Dışa Aktar işlemi
analiz tamamlanana kadar bekler.

Ağız şekli çizimleri Daniel Wolf'a aittir.
