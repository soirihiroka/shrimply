# Impor

Di desktop, pilih **Buka Proyek** lalu pilih berkas proyek atau linimasa, kemudian pilih lokasi untuk menyimpan proyek `.shrimp` hasil konversi. Periksa peringatan impor dan bandingkan suntingan hasil konversi dengan aslinya sebelum melanjutkan.

## Format proyek yang didukung

| Editor atau format | Berkas |
| --- | --- |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| Sony / MAGIX VEGAS Pro | `.veg` |

Jika pemilih berkas menampilkan bundel `.fcpxmld` sebagai folder, buka `Info.fcpxml` di dalamnya.

## Penanganan media saat impor

Pastikan media yang dirujuk tetap tersedia pada jalur di linimasa sumber. Menyimpan proyek yang diimpor akan menulis media MKV dan WebM hasil remux sebagai MP4 di sebelah berkas `.shrimp` yang baru. Klip yang berbagi sumber yang sama akan berbagi satu MP4. Tautkan ulang berkas MKV atau WebM yang hilang sebelum mengimpor. Berkas lain yang hilang tetap tertaut untuk ditautkan ulang di Shrimply.

Untuk merender linimasa yang diimpor dari terminal, buka dan simpan sebagai `.shrimp` di editor terlebih dahulu. Lihat [CLI](cli.md#render-a-project).

## VEGAS Pro

Buka berkas `.veg` asli dan pertahankan jalur relatif media. Shrimply mengimpor trek, potongan, titik masuk dan keluar, serta grup. Penanda menjadi komentar. Periksa kecepatan dan efek pudar. Sebelum mengimpor, render judul, media yang dihasilkan, proyek bertingkat, dan efek yang ingin Anda pertahankan di VEGAS.
