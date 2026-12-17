# Impor

Di desktop, pilih **Buka Proyek**, pilih berkas proyek atau linimasa dari editor video lain, lalu pilih lokasi untuk menyimpan proyek `.shrimp` hasil konversi. Tinjau peringatan konversi apa pun dan periksa linimasa terhadap suntingan aslinya sebelum melanjutkan.

## Format proyek dan linimasa yang didukung

| Editor atau format | Berkas yang diterima |
| --- | --- |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| [VEGAS Pro](import/vegas.md) | `.veg` |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |

Jika pemilih berkas Anda membuka bundel `.fcpxmld` sebagai folder, pilih `Info.fcpxml` di dalamnya.

## Penanganan media saat impor

Simpan media yang dirujuk pada jalur yang tercatat di linimasa sumber (atau dalam folder relatif yang sama saat memindahkan proyek antar-komputer). Menyimpan proyek hasil konversi akan melakukan remux sumber MKV dan WebM yang dirujuk secara lossless ke MP4 di sebelah berkas `.shrimp` baru, berbagi satu MP4 di seluruh klip yang merujuk sumber yang sama. Tautkan ulang berkas MKV atau WebM yang hilang di editor aslinya sebelum mengonversi; berkas luring lainnya mempertahankan jalur tersimpannya agar Anda dapat menautkannya ulang di Shrimply.

Untuk merender linimasa yang diimpor dari terminal, buka dan simpan sebagai `.shrimp` di editor terlebih dahulu; lihat [CLI](cli.md#render-a-project).
