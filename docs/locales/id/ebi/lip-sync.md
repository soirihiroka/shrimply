# Sinkronisasi Bibir

`mouth()` mencocokkan mulut karakter dengan ucapan, menggunakan bentuk-bentuk dari
[Rhubarb Lip Sync](https://github.com/DanielSWolf/rhubarb-lip-sync#mouth-shapes).

## Menggunakan bentuk mulut dalam ekspresi

`mouth()` menggunakan campuran master pada waktu saat ini. `mouth([1])` menggunakan trek
audio 1. `mouth([0, 2])` menggunakan trek-trek tersebut.

Hasilnya adalah salah satu dari bentuk berikut:

| Bentuk | Contoh | Penggunaan |
| --- | --- | --- |
| `A` | <img src="../img/rhubarb/lisa-A.svg" alt="Bentuk mulut Rhubarb A, dengan bibir tertutup" width="140"> | Mulut tertutup untuk bunyi M, B, dan P. |
| `B` | <img src="../img/rhubarb/lisa-B.svg" alt="Bentuk mulut Rhubarb B, dengan gigi terkatup" width="140"> | Mulut sedikit terbuka dengan gigi terkatup, digunakan untuk sebagian besar konsonan dan bunyi seperti “ee.” |
| `C` | <img src="../img/rhubarb/lisa-C.svg" alt="Bentuk mulut Rhubarb C, terbuka sedang" width="140"> | Mulut terbuka untuk vokal seperti “eh” dan “ae.” |
| `D` | <img src="../img/rhubarb/lisa-D.svg" alt="Bentuk mulut Rhubarb D, terbuka lebar" width="140"> | Mulut terbuka lebar untuk vokal seperti “aa.” |
| `E` | <img src="../img/rhubarb/lisa-E.svg" alt="Bentuk mulut Rhubarb E, sedikit membulat" width="140"> | Mulut sedikit membulat untuk bunyi seperti “off” dan “bird.” |
| `F` | <img src="../img/rhubarb/lisa-F.svg" alt="Bentuk mulut Rhubarb F, dengan bibir mengerucut" width="140"> | Bibir mengerucut untuk bunyi seperti “you,” “show,” dan “way.” |
| `G` | <img src="../img/rhubarb/lisa-G.svg" alt="Bentuk mulut Rhubarb G, dengan gigi atas menyentuh bibir bawah" width="140"> | Gigi atas menyentuh bibir bawah untuk bunyi F dan V. |
| `H` | <img src="../img/rhubarb/lisa-H.svg" alt="Bentuk mulut Rhubarb H, dengan lidah di belakang gigi atas" width="140"> | Lidah terangkat di belakang gigi atas untuk bunyi L panjang. |
| `X` | <img src="../img/rhubarb/lisa-X.svg" alt="Bentuk mulut Rhubarb X, dengan bibir tertutup rileks" width="140"> | Posisi diam rileks yang digunakan untuk jeda dalam ucapan. |

`A` hingga `F` adalah bentuk dasar. `G`, `H`, dan `X` adalah bentuk
lanjutan yang dapat meningkatkan kualitas animasi saat karya seni karakter mendukungnya.

Gunakan `match` untuk memetakan bentuk mulut ke nilai properti. Kasus `_`
mencakup bentuk-bentuk yang tersisa.

```ebi
match mouth() {
    case "A" { return 0 }
    case "B" { return 1 }
    case _ { return 2 }
}
```

Saat pratinjau masih menganalisis, `mouth()` melaporkan bahwa proses sedang memuat.
Ekspor menunggu hingga analisis selesai.

Ilustrasi bentuk mulut oleh Daniel Wolf.
