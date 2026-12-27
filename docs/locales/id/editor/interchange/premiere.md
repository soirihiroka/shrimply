# Adobe Premiere Pro

Shrimply mengimpor proyek Premiere Pro asli (`.prproj`) dan berkas XML Final
Cut Pro 7 lawas (`.xml`, root `xmeml`), serta mengekspor FCP7 XML (`.xml`)
untuk Premiere Pro. Di Premiere Pro, pilih **File → Export → Final Cut Pro XML**
untuk mengekspor sekuens (lihat
[panduan ekspor XML Adobe](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html)).
Berkas `xmeml` lawas dari editor lain, termasuk DaVinci Resolve, mengikuti
aturan yang sama. Lihat [Pertukaran Linimasa](../interchange.md#media-handling)
untuk penanganan jalur media dan MKV/WebM.

## Impor

Hanya baris **Didukung** dan **Perkiraan** di bawah ini yang dikonversi;
selebihnya diabaikan.

| Fitur Premiere Pro | Status | Hasil yang Anda dapatkan |
| --- | --- | --- |
| Pemilihan sekuens | Perkiraan | Hanya sekuens pertama dalam berkas yang diimpor. Ekspor satu sekuens ke XML untuk memilih yang lain. |
| Nama proyek, frame rate, dan ukuran kanvas | Didukung | Diambil dari sekuens. Menggunakan ukuran kanvas bawaan Shrimply jika dimensi tidak ada. |
| Trek video dan audio | Didukung | Urutan trek dan status aktif/bisu dipertahankan. |
| Trek stereo terpisah (`.xml`) | Didukung | Trek saluran stereo berpasangan yang diekspor oleh Premiere digabungkan kembali menjadi satu trek. |
| Klip, potongan, celah, pemangkasan, indeks aliran, dan status aktif klip | Didukung | Klip video, gambar, dan audio berbasis berkas mempertahankan rentang linimasa, pemangkasan sumber, durasi, indeks aliran (`.xml`), grup A/V tertaut (`.xml`), dan status aktif/bisu. |
| Klip tumpang tindih | Perkiraan | Dipindahkan ke trek yang berdekatan. |
| Jalur media lokal | Didukung | Diselesaikan dari proyek atau XML. `.prproj` asli juga menggunakan jalur relatif tersimpan sebagai cadangan saat proyek dan media dipindahkan bersama. Berkas luring mempertahankan jalurnya untuk ditautkan ulang. |
| Kecepatan konstan, mundur, dan beku | Perkiraan | Kecepatan maju, pemutaran mundur, dan bingkai beku diimpor baik di `.prproj` maupun `.xml` (`Time Remap`). Speed ramp variabel diabaikan. |
| Transisi | Perkiraan | Transisi potongan (Cross Fade, Pudar Melalui Warna, Usap, Iris, Usap Jam, Geser, Dorong, Zoom, Putar, Balik, crossfade audio) dan pudar tepi diperkirakan baik di `.prproj` maupun `.xml`. |
| Transformasi, pangkas, opasitas, dan mode campuran (`.xml`) | Perkiraan | Basic Motion (posisi, skala, rotasi, titik jangkar), Crop, Opasitas (termasuk keyframe), dan mode campuran `<compositeMode>` diimpor dari `.xml`. Diabaikan di `.prproj`. |
| Level audio, pan, dan filter umum (`.xml`) | Perkiraan | Level Audio, Pan Audio (termasuk keyframe), dan filter video/audio yang dikenali diperkirakan dari `.xml`. Diabaikan di `.prproj`. |
| Sekuens bersarang, matte warna, bilah, dan judul teks (`.xml`) | Perkiraan | Item `<sequence>` bersarang menjadi sekuens terlipat; generator Color Matte, Bars, dan Text menjadi latar belakang atau klip teks yang dapat disunting di `.xml`. Diabaikan di `.prproj`. |
| Penanda sekuens dan klip (`.xml`) | Perkiraan | Penanda sekuens menjadi komentar berkode warna sesuai aslinya; penanda klip menempel pada klip di `.xml`. Diabaikan di `.prproj`. |
| Klip multikamera, trek data, takarir, dan perutean mixer | Tidak diimpor | Diabaikan. |

## Ekspor

Pilih **Final Cut Pro 7 XML (`.xml`)** di bawah **Ekspor → Jenis berkas**.
Memerlukan laju bingkai bilangan bulat atau NTSC.

| Fitur Shrimply | Status | Hasil yang diterima Premiere Pro |
| --- | --- | --- |
| Pengaturan sekuens, trek, potongan, pemangkasan, dan indeks aliran | Didukung | Ukuran kanvas, laju, trek video/audio, pengaktifan trek dan klip, grup A/V tertaut (`<link>`), dan indeks aliran `<sourcetrack>`. |
| Kecepatan konstan, mundur, dan beku | Didukung | Diekspor sebagai `Time Remap` (persentase `speed` dan penanda `reverse`). Speed ramp variabel diabaikan. |
| Transisi potongan dan pudar tepi | Perkiraan | Transisi potongan di antara klip yang bersentuhan dan pudar intro/outro klip diekspor sebagai elemen `<transitionitem>`. |
| Transformasi, pangkas, opasitas, dan mode campuran | Perkiraan | Basic Motion (skala, rotasi, pusat, titik jangkar), Crop, dan Opasitas diekspor dengan keyframe; mode campuran diekspor melalui `<compositeMode>`. |
| Pengubah visual dan audio | Perkiraan | Pengubah video yang dikenali (buram, tajamkan, vinyet, balikkan, pendar, kunci kroma/luma, koreksi/gradasi warna, LUT, cermin, pikselasi, posterisasi, ambang batas, emboss, deteksi tepi, distorsi lensa, butiran film, bayangan jatuh) dan pengubah audio (filter low/high-pass, nada, EQ, kompresor, limiter, noise gate, gema, chorus, tremolo, reverb, distorsi, kenyaringan) diekspor sebagai simpul `<filter>` dengan parameter berkeyframe. |
| Penguatan dan pan audio | Perkiraan | Penguatan gabungan klip dan trek diekspor sebagai Audio Levels (dengan keyframe); pan diekspor sebagai Audio Pan (dengan keyframe). |
| Generator dan klip teks | Perkiraan | Klip Warna Solid, Pola Uji, Derau Putih, dan Teks diekspor sebagai elemen `<generatoritem>`. |
| Sekuens terlipat | Perkiraan | Diekspor sebagai item `<sequence>` bersarang di dalam `<clipitem>`. |
| Komentar linimasa dan penanda klip | Perkiraan | Diekspor sebagai elemen `<marker>` sekuens dan klip yang cocok warnanya. |
| Takarir dan masker efek | Tidak diekspor | Diabaikan; ekspor takarir secara terpisah melalui [Ekspor](../export.md#captions-and-plain-text). |
