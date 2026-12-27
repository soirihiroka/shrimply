# Pertukaran Linimasa

Shrimply mengimpor berkas proyek dan linimasa dari editor video lain serta
mengekspor kembali linimasa yang dapat diedit tanpa mendekode atau mengodekan
ulang media Anda.

- **Impor**: Di desktop, pilih **Buka Proyek**, pilih berkas proyek atau
  linimasa dari editor lain, lalu pilih lokasi untuk menyimpan proyek
  `.shrimplydb` hasil konversi. Tinjau peringatan konversi apa pun dan periksa
  linimasa terhadap suntingan aslinya sebelum melanjutkan.
- **Ekspor**: Klik **Ekspor** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) lalu pilih
  format linimasa di bawah **Ekspor → Jenis berkas** untuk terus menyunting di
  aplikasi lain. Untuk berkas video, audio, atau subtitel yang dirender, lihat
  [Ekspor](export.md).

## Editor dan format yang didukung

Buka halaman editor atau format mana saja untuk melihat tabel impor dan ekspor
terperinci, aturan konversi yang tepat, serta catatannya.

| Editor atau format | Impor | Ekspor |
| --- | --- | --- |
| [Adobe Premiere Pro](interchange/premiere.md) | `.prproj`, FCP7 XML (`.xml`) | FCP7 XML (`.xml`) |
| [Final Cut Pro](interchange/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), FCP7 XML (`.xml`) | `.fcpxml`, FCP7 XML (`.xml`) |
| [DaVinci Resolve](interchange/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` | `.otio`, `.fcpxml`, `.xml`, `.edl` |
| [Kdenlive](interchange/kdenlive.md) | `.kdenlive` | `.kdenlive`, `.otio` |
| [VEGAS Pro](interchange/vegas.md) | `.veg` | Tidak ada |
| [OpenTimelineIO](interchange/otio.md) | `.otio` | `.otio` |
| [CMX 3600 EDL](interchange/edl.md) | Tidak ada | `.edl` |

Jika pemilih berkas Anda membuka bundel `.fcpxmld` sebagai folder, pilih
`Info.fcpxml` di dalamnya.

## Matriks fitur impor

| Fitur | Premiere (`.prproj`) | FCP7 XML (`.xml`) | Final Cut Pro (`.fcpxml`) | Resolve (`.drp` / `.drt`) | VEGAS (`.veg`) | Kdenlive (`.kdenlive`) | OTIO (`.otio`) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Trek, potongan, celah, pemangkasan | Didukung | Didukung | Didukung | Didukung | Didukung | Didukung | Didukung |
| Pengaktifan trek / klip | Didukung | Didukung | Didukung | Perkiraan | Didukung | Didukung | Didukung |
| Aliran media alternatif | Tidak diimpor | Didukung | Didukung | Didukung | Perkiraan | Didukung | Perkiraan |
| Kecepatan, mundur, beku | Perkiraan | Perkiraan | Perkiraan | Tidak diimpor | Perkiraan | Didukung | Perkiraan |
| Transisi potongan & pudar | Perkiraan | Perkiraan | Perkiraan | Perkiraan | Perkiraan | Perkiraan | Perkiraan |
| Transformasi & pangkas (dengan keyframe) | Tidak diimpor | Perkiraan | Perkiraan | Tidak diimpor | Tidak diimpor | Perkiraan | Tidak diimpor |
| Opasitas & mode campuran | Tidak diimpor | Didukung | Didukung | Tidak diimpor | Perkiraan | Didukung | Perkiraan |
| Efek visual & warna | Tidak diimpor | Perkiraan | Perkiraan | Tidak diimpor | Tidak diimpor | Perkiraan | Tidak diimpor |
| Penguatan audio, pan & efek | Tidak diimpor | Perkiraan | Perkiraan | Tidak diimpor | Perkiraan | Perkiraan | Perkiraan |
| Judul & generator | Tidak diimpor | Perkiraan | Perkiraan | Tidak diimpor | Tidak diimpor | Perkiraan | Perkiraan |
| Takarir / subtitel | Tidak diimpor | Tidak diimpor | Perkiraan | Perkiraan | Tidak diimpor | Perkiraan | Tidak diimpor |
| Sekuens bersarang / terlipat | Tidak diimpor | Perkiraan | Perkiraan | Perkiraan | Tidak diimpor | Perkiraan | Perkiraan |
| Penanda & komentar | Tidak diimpor | Perkiraan | Perkiraan | Tidak diimpor | Perkiraan | Perkiraan | Perkiraan |

## Matriks fitur ekspor

| Fitur | FCP7 XML (`.xml`) | Final Cut Pro (`.fcpxml`) | Kdenlive (`.kdenlive`) | OpenTimelineIO (`.otio`) | CMX 3600 EDL (`.edl`) |
| --- | --- | --- | --- | --- | --- |
| Trek, potongan, celah, pemangkasan | Didukung | Didukung | Didukung | Didukung | Hanya satu trek video |
| Pengaktifan trek / klip | Didukung | Didukung | Didukung | Didukung | Hanya klip yang aktif |
| Aliran media alternatif | Didukung | Didukung | Didukung | Perkiraan | Tidak diekspor |
| Kecepatan, mundur, beku | Didukung | Didukung | Didukung | Didukung | Kecepatan maju (`M2`) |
| Speed ramp variabel | Tidak diekspor | Perkiraan | Tidak diekspor | Tidak diekspor | Tidak diekspor |
| Transisi potongan & pudar | Perkiraan | Perkiraan | Hanya pudar tepi | Perkiraan | Larut (`D`) |
| Transformasi & pangkas (dengan keyframe) | Perkiraan | Perkiraan | Perkiraan | Tidak diekspor | Tidak diekspor |
| Opasitas & mode campuran | Didukung | Didukung | Didukung | Perkiraan | Tidak diekspor |
| Efek visual & warna | Perkiraan | Perkiraan | Perkiraan | Tidak diekspor | Tidak diekspor |
| Penguatan audio, pan & efek | Perkiraan | Perkiraan | Perkiraan | Perkiraan | Tidak diekspor |
| Judul & generator | Perkiraan | Perkiraan | Perkiraan | Perkiraan | Tidak diekspor |
| Takarir / subtitel | Tidak diekspor | Perkiraan | Tidak diekspor | Tidak diekspor | Tidak diekspor |
| Sekuens bersarang / terlipat | Perkiraan | Perkiraan | Perkiraan | Perkiraan | Tidak diekspor |
| Penanda & komentar | Perkiraan | Perkiraan | Perkiraan | Perkiraan | Perkiraan (`* LOC:`) |
| Batas laju bingkai | Bulat atau NTSC | Laju rasional apa saja | Laju rasional apa saja | Laju rasional apa saja | 23.976, 24, 25, 29.97, 30 fps |

<span id="media-handling-on-import"></span>

## Penanganan media

- **Saat impor**: Simpan media yang dirujuk pada jalur yang tercatat di linimasa
  sumber (atau dalam folder relatif yang sama saat memindahkan proyek
  antar-komputer). Menyimpan proyek hasil konversi menyalin aliran dari setiap
  berkas MKV atau WebM yang dirujuk tanpa pengodean ulang. Shrimply menggunakan
  MP4 jika dapat mempertahankan semua trek, dan MKV untuk VP8 atau aliran lain
  yang memerlukan Matroska. Klip yang berbagi sumber menggunakan satu salinan di
  sebelah berkas `.shrimplydb` yang baru. Anda dapat menautkan ulang media yang
  hilang di Shrimply.
- **Saat ekspor**: Linimasa yang diekspor tertaut langsung ke berkas media
  lokal asli, jadi kirimkan berkas sumber bersama linimasa yang diekspor dan
  tautkan kembali jika Anda memindahkannya. Media yang terikat/tertanam harus
  ditautkan ulang ke berkas lokal sebelum mengekspor linimasa.

Untuk merender linimasa yang diimpor dari terminal, buka dan simpan sebagai
`.shrimplydb` di editor terlebih dahulu; lihat [CLI](cli.md#render-a-project).
