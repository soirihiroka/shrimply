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

Simpan media yang dirujuk pada jalur yang tercatat di linimasa sumber (atau dalam folder relatif yang sama saat memindahkan proyek antar-komputer). Saat menyimpan, Shrimply menyalin aliran dari setiap sumber MKV atau WebM sekali ke folder proyek tanpa pengodean ulang. Shrimply menggunakan MP4 jika memungkinkan dan MKV untuk VP8 atau bila diperlukan. Anda dapat menautkan ulang media yang hilang nanti.

Untuk merender linimasa yang diimpor dari terminal, buka dan simpan sebagai `.shrimp` di editor terlebih dahulu; lihat [CLI](cli.md#render-a-project).
