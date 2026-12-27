# Kdenlive

Shrimply mengimpor dan mengekspor berkas proyek Kdenlive (`.kdenlive`, MLT XML).
Impor menggunakan jalur media asli dan mengabaikan proksi; ekspor menulis
proyek `.kdenlive` mandiri yang merujuk ke berkas media lokal Anda. Lihat
[Pertukaran Linimasa](../interchange.md#media-handling) untuk penanganan jalur
media dan MKV/WebM.

Hanya baris **Didukung** dan **Perkiraan** yang ditransfer; selebihnya
diabaikan.

## Proyek dan linimasa

| Fitur Kdenlive | Impor | Ekspor | Catatan |
| --- | --- | --- | --- |
| Laju bingkai dan ukuran kanvas | Didukung | Didukung | Dibaca dari dan ditulis ke `<profile>` MLT. |
| Aspek piksel, mode pindai, metadata warna, nama profil, dan pengaturan audio | Tidak diimpor | Tidak diekspor | Shrimply mempertahankan nilai bawaannya saat impor dan menulis metadata 709 progresif piksel persegi saat ekspor. |
| Nama proyek | Perkiraan | Didukung | Impor menggunakan nama berkas `.kdenlive`; ekspor menulis nama proyek Shrimply ke tractor sekuens utama. |
| Urutan trek video dan audio | Didukung | Didukung | Trek hitam dan trek pratinjau linimasa diabaikan saat impor; ekspor membuat `black_track` standar ditambah tractor trek audio dan video. |
| Status aktif trek | Didukung | Didukung | Dipetakan ke dan dari atribut `hide` MLT (`audio`, `video`, atau `both`). |
| Penguatan audio trek | Perkiraan | Didukung | Filter `volume` / `gain` trek konstan dipetakan langsung ke dan dari penguatan trek audio Shrimply. |
| Celah, posisi klip, pemangkasan masuk/keluar, dan durasi sumber | Didukung | Didukung | Posisi, celah `<blank>`, dan pemangkasan `in`/`out` inklusif MLT mengikuti laju bingkai proyek. |
| Kedua lajur dari satu trek Kdenlive | Perkiraan | Tidak diekspor | Saat impor, setiap lajur yang tidak kosong menjadi trek tersendiri dan campuran antar-lajur dibuang. |
| Sekuens bersarang | Perkiraan | Perkiraan | Sekuens bersarang yang digunakan menjadi sekuens terlipat saat impor dan sekuens `<tractor>` bersarang di `main_bin` saat ekspor. |
| Campuran, crossfade, wipe, dan komposisi | Tidak diimpor | Tidak diekspor | Campuran dan komposisi tingkat trek diabaikan; pudar tepi klip didukung (lihat Efek video/audio di bawah). |
| Panduan linimasa dan penanda klip | Perkiraan | Perkiraan | Panduan sekuens dan warna kategori dipetakan ke dan dari komentar linimasa; penanda klip menempel melalui `kdenlive:markers`. Panduan titik menggunakan satu bingkai saat impor. |
| Grup klip, zona, catatan, folder bin, gambar mini, dan klip bin yang tidak digunakan | Tidak diimpor | Tidak diekspor | Dibuang. |

## Media dan generator

| Sumber Kdenlive | Impor | Ekspor | Catatan |
| --- | --- | --- | --- |
| Berkas video dan audio | Didukung | Didukung | Mempertahankan aliran video/audio yang dipilih (`vstream`/`astream`) dan status klip nonaktif. |
| JPEG, PNG, WebP, BMP, TIFF, GIF, SVG, dan PDF | Didukung | Didukung | Diimpor sebagai gambar (halaman pertama untuk PDF); diekspor sebagai produser `avformat` lokal. |
| Gambar berlapis Krita dan PSD | Didukung | Didukung | Lapisan diimpor dengan penskalaan nearest-neighbor. |
| Kecepatan konstan, pemutaran mundur, dan penjagaan nada | Didukung | Didukung | Ditransfer melalui `timewarp` MLT (`warp_speed`, `warp_resource`, `warp_pitch`). Bingkai beku diekspor dengan filter `freeze` MLT. |
| Kecepatan variabel (pemetaan ulang waktu) | Tidak diimpor | Tidak diekspor | Speed ramp diabaikan; gunakan `.fcpxml` untuk speed ramp. |
| Dimensi sumber, pilihan aliran, dan rotasi media | Didukung | Didukung | Pilihan aliran ditransfer di kedua arah; rotasi EXIF/wadah dibaca saat impor. |
| Proksi | Perkiraan | Tidak diekspor | Impor selalu menggunakan jalur berkas asli dan mengabaikan proksi. |
| Warna solid | Didukung | Didukung | Ditransfer melalui produser `color` MLT termasuk alfa. |
| Bilah warna | Perkiraan | Perkiraan | Dipetakan antara `frei0r.test_pat_B` dan Pola Uji milik Shrimply. |
| Derau putih | Perkiraan | Perkiraan | Dipetakan antara `noise` MLT dan generator Derau Putih milik Shrimply. |
| Penghitung, termasuk bunyi bipnya | Perkiraan | Tidak diekspor | Diimpor sebagai teks animasi ditambah klip sinus 1 kHz satu bingkai. |
| Klip judul (`kdenlivetitle`) | Tidak diimpor | Perkiraan | Ekspor menulis klip teks Shrimply sebagai XML `kdenlivetitle` (`QGraphicsTextItem`) dengan font, ukuran, warna, tebal/miring, dan perataan. |
| Sekuens gambar, tayangan slide, dan penampung media hilang | Tidak diimpor | Tidak diekspor | Jalur media yang hilang dipertahankan untuk penautan ulang saat impor. |

Klip bilah warna, derau putih, dan penghitung di proyek Kdenlive biasanya
disimpan dalam berkas `.mlt` terpisah di sebelah proyek; berkas-berkas tersebut
harus dapat dibaca selama proses impor.

## Efek video

Saat impor, hanya efek yang aktif pada klip linimasa yang diimpor (efek pada
klip bin, trek, atau sekuens dilewati).

| Efek Kdenlive | Impor | Ekspor | Catatan |
| --- | --- | --- | --- |
| Transformasi (`qtblend`) | Perkiraan | Perkiraan | Posisi, skala, rotasi, opasitas, dan keyframe ditransfer di kedua arah (termasuk skala non-seragam). Transformasi bertumpuk digabungkan saat impor. |
| Mode campuran (`qtblend`) | Didukung | Didukung | Normal, Add, Multiply, Screen, Overlay, Darken, Lighten, Color Dodge, Color Burn, Hard Light, Soft Light, Difference, dan Exclusion dipetakan secara asli. Mode yang tidak dikenal menjadi Normal. |
| Pangkas (`qtcrop`) | Perkiraan | Perkiraan | Pemangkasan persegi panjang beranimasi ditransfer di kedua arah. Padding membulat, melingkar, atau berwarna menjadi persegi panjang polos saat impor. |
| Buram Gaussian, kotak, dan terarah | Perkiraan | Perkiraan | `avfilter.gblur` mempertahankan bidang RGB/Alpha/RGBA dan keyframe; `avfilter.dblur` mempertahankan radius dan sudut; buram kotak diperkirakan dengan buram Gaussian saat impor. |
| Kunci kroma dan kunci luma | Perkiraan | Perkiraan | `chroma` (warna kunci, kemiripan) dan `frei0r.lumakey` (ambang batas, kelembutan, balikkan) ditransfer dengan keyframe. |
| Lift / gamma / gain dan keseimbangan putih | Didukung | Didukung | `lift_gamma_gain` per kanal RGB dan suhu Kelvin `frei0r.colgate` dipetakan ke dan dari Gradasi Warna Shrimply dengan keyframe. |
| Saturasi, pergeseran rona, kecerahan, kontras, dan `avfilter.eq` | Didukung | Didukung | Dipetakan ke dan dari Koreksi Warna dengan keyframe (`avfilter.eq`, `frei0r.hueshift0r`, `brightness`). |
| 3D LUT (`avfilter.lut3d`) | Didukung | Didukung | Mentransfer jalur berkas LUT secara langsung. |
| Balikkan, cermin / balik, pikselasi, vinyet, tajamkan, duotone, posterisasi, ambang batas, pendar, emboss, deteksi tepi, kaleidoskop, distorsi lensa, aberasi kromatik, glitch, derau / butiran, dithering | Perkiraan | Perkiraan | Dipetakan ke dan dari efek MLT/`frei0r`/`avfilter` yang sesuai dengan parameter beranimasi jika didukung. |
| Fade dari atau ke hitam | Didukung | Didukung | Dipetakan ke dan dari fade intro dan outro klip (`fade_from_black`, `fade_to_black`). |
| Koreksi warna selektif, buram radial/zoom, bayangan jatuh, dan efek video lainnya | Tidak diimpor | Tidak diekspor | Diabaikan. |

## Masker efek

| Masker Kdenlive | Impor | Ekspor | Catatan |
| --- | --- | --- | --- |
| Alpha Shapes persegi panjang dan elips (`mask_start-frei0r.alphaspot`) | Perkiraan | Perkiraan | Mentransfer posisi, ukuran, rotasi, pelembutan tepi, balikkan, dan keyframe untuk semua pengubah video raster yang didukung di atas. |
| Bentuk masker lain, mode, grup bersarang, atau grup dengan efek tidak didukung | Tidak diimpor | Tidak diekspor | Diabaikan. |

## Efek audio

| Fitur audio Kdenlive | Impor | Ekspor | Catatan |
| --- | --- | --- | --- |
| Fade masuk dan fade keluar klip | Didukung | Didukung | Dipetakan ke dan dari fade audio klip (`fadein`, `fadeout`). |
| Gain konstan dan volume beranimasi | Didukung | Didukung | Dipetakan ke dan dari pengubah Gain desibel (`volume`) dengan keyframe. |
| Volume / gain trek | Perkiraan | Didukung | Penguatan trek konstan dipetakan ke dan dari `<filter mlt_service="volume">` trek. |
| Pan / keseimbangan, filter low-pass / high-pass, pergeseran nada, EQ 3-band, kompresor, limiter, noise gate, gema, chorus, tremolo, normalisasi kenyaringan | Perkiraan | Perkiraan | Dipetakan ke dan dari `panner`, `avfilter.lowpass`, `avfilter.highpass`, `rbpitch`, `ladspa.1197`, `avfilter.acompressor`, `avfilter.alimiter`, `avfilter.agate`, `avfilter.aecho`, `avfilter.chorus`, `avfilter.tremolo`, dan `loudness` dengan keyframe. |
| Reverb, distorsi, dan semua efek audio lainnya | Tidak diimpor | Tidak diekspor | Diabaikan. |

## Subtitel

| Fitur subtitel Kdenlive | Impor | Ekspor | Catatan |
| --- | --- | --- | --- |
| Subtitel pada sekuens aktif (ASS) | Perkiraan | Tidak diekspor | Saat impor, pengaturan waktu, teks, jeda baris, dan spasi tetap ikut terbawa dengan gaya bawaan rata tengah di bagian bawah; trek tersembunyi tetap dinonaktifkan. Untuk ekspor, simpan subtitel ASS mandiri melalui [Ekspor](../export.md#captions-and-plain-text). |
| Subtitel di sekuens bersarang dan format subtitel lainnya | Tidak diimpor | Tidak diekspor | Diabaikan. |

## Saat impor terhenti

Proses impor tidak menuliskan apa pun jika struktur proyek tidak valid, atau jika
efek yang didukung maupun berkas lampiran yang dibutuhkannya rusak formatnya.
Ini mencakup berkas proyek yang rusak, laju bingkai atau linimasa yang hilang,
nilai yang tidak valid pada efek yang didukung, serta PDF, gambar berlapis,
berkas subtitel, atau berkas generator yang tidak dapat dibaca.
