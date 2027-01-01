# Final Cut Pro

Shrimply mengimpor dan mengekspor Final Cut Pro XML (`.fcpxml`), serta juga
membuka bundel `.fcpxmld` (pilih `Info.fcpxml` di dalam bundel jika pemilih
berkas Anda membukanya sebagai folder). Di Final Cut Pro, aktifkan linimasa
lalu pilih **File → Export XML**. Untuk Final Cut Pro 7 XML lawas (`.xml`, root
`xmeml`), lihat [Adobe Premiere Pro](premiere.md). Lihat
[Pertukaran Linimasa](../interchange.md#media-handling) untuk penanganan jalur
media dan MKV/WebM.

Hanya baris **Didukung** dan **Perkiraan** yang ditransfer; selebihnya
diabaikan.

| Fitur Final Cut Pro | Impor | Ekspor | Catatan |
| --- | --- | --- | --- |
| Pemilihan proyek | Perkiraan | Didukung | Impor membaca linimasa proyek pertama; ekspor menulis linimasa Shrimply yang aktif. |
| Nama proyek, ukuran kanvas, dan laju bingkai | Didukung | Didukung | Laju bingkai rasional apa saja didukung di kedua arah. |
| Alur cerita, klip terhubung, jalur, dan celah | Didukung | Didukung | Alur cerita utama/sekunder, jalur terhubung, dan celah disejajarkan ke kisi bingkai. |
| Klip video, gambar diam, dan audio | Didukung | Didukung | Klip berbasis berkas mempertahankan pemangkasan, suntingan terpisah, pemilihan aliran (`srcID`), status aktif, dan jalur media lokal. Saat impor, proksi digunakan sebagai cadangan jika media asli tidak ada. |
| Klip majemuk, tersinkronisasi, multikamera, dan audisi | Perkiraan | Perkiraan | Saat impor, klip majemuk/tersinkronisasi diratakan, klip multikamera menggunakan sudut pandang yang dipilih, dan audisi menggunakan klip aktif. Saat ekspor, sekuens terlipat menjadi item `<ref-clip>` majemuk `<media>`. |
| Penyesuaian spasial, transformasi, dan pangkas | Perkiraan | Perkiraan | Skala, posisi, titik jangkar, rotasi, dan pemangkasan/pangkas (`adjust-crop`) ditransfer dengan kurva `<keyframeAnimation>` di kedua arah. |
| Opasitas dan mode pencampuran | Didukung | Didukung | Opasitas statis dan berkeyframe (`adjust-blend`) serta semua mode pencampuran standar ditransfer di kedua arah. |
| Pengaturan ulang waktu (`timeMap`, `conform-rate`) | Perkiraan | Perkiraan | Kecepatan konstan, mundur, dan beku ditransfer secara asli; speed ramp variabel berubah menjadi keyframe kecepatan bertingkat saat impor dan titik `<timeMap>` tersampel saat ekspor. |
| Transisi (`<transition>`) | Perkiraan | Perkiraan | Transisi potongan dan pudar tepi video ditransfer pada alur cerita (`<spine>`); jenis transisi yang dikenali dipetakan berdasarkan nama. |
| Volume audio, fade, dan pan | Perkiraan | Perkiraan | Volume dB statis dan berkeyframe (`adjust-volume`), `fadeIn`/`fadeOut`, serta `adjust-panner` statis/berkeyframe ditransfer di kedua arah. |
| Filter video dan audio umum | Perkiraan | Perkiraan | Pengubah yang dikenali (buram, tajamkan, vinyet, balikkan, pendar, kunci kroma/luma, penyesuaian/gradasi warna, LUT, cermin, pikselasi, posterisasi, ambang batas, emboss, deteksi tepi, distorsi lensa, butiran film, bayangan jatuh, EQ, filter low/high-pass, nada, kompresor, limiter, noise gate, gema, chorus, tremolo, reverb, distorsi, kenyaringan) ditransfer sebagai efek `<filter-video>` / `<filter-audio>` dengan parameter berkeyframe. Efek tidak dikenal dan templat Motion diabaikan. |
| Generator warna solid, bilah, dan derau | Perkiraan | Perkiraan | Warna Solid, Bilah Warna SMPTE / Pola Uji, dan Derau Putih ditransfer sebagai klip generator `<video>`. |
| Judul | Perkiraan | Perkiraan | Teks yang dapat disunting, jenis huruf, ukuran, warna, tebal/miring, perataan, dan penyesuaian visual ditransfer melalui `<title>`. |
| Subtitel | Perkiraan | Perkiraan | Trek subtitel ditransfer sebagai elemen `<caption>` beserta pengaturan waktu, teks, dan peran bahasa. |
| Penanda dan penanda bab | Perkiraan | Perkiraan | Penanda klip menempel pada klip; komentar linimasa ditransfer sebagai elemen `<marker>` pada spine. |
