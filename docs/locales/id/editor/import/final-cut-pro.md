# Final Cut Pro

Buka ekspor XML Final Cut Pro (`.fcpxml`) atau bundel (`.fcpxmld`). Jika
pemilih berkas membuka `.fcpxmld` sebagai folder, pilih `Info.fcpxml` di
dalamnya. Di Final Cut Pro, aktifkan linimasa dan pilih
**File → Export XML**. Untuk Final Cut Pro 7 XML lama (`.xml`, root `xmeml`),
lihat [Adobe Premiere Pro](premiere.md). Lihat
[Impor](../import.md#media-handling-on-import) untuk penanganan MKV dan WebM.

Hanya baris **Didukung** dan **Perkiraan** di bawah ini yang dikonversi; semua
yang lain diabaikan.

| Fitur Final Cut Pro | Status | Yang Anda dapatkan |
| --- | --- | --- |
| Pemilihan proyek | Perkiraan | Hanya linimasa proyek pertama dalam ekspor yang diimpor. Ekspor satu proyek pada satu waktu untuk membuat proyek Shrimply yang terpisah. |
| Nama proyek, ukuran kanvas, dan laju bingkai | Didukung | Nama proyek berasal dari elemen proyek (kembali menggunakan nama berkas jika tidak ada); ukuran kanvas dan laju bingkai berasal dari format sekuens (atau nama format yang telah ditentukan), dan menggunakan bawaan Shrimply jika tidak tersedia. |
| Alur cerita, klip terhubung, dan celah | Didukung | Alur cerita utama, alur cerita sekunder, jalur terhubung, dan celah yang dimulai dari nol berdasarkan `tcStart`. Suntingan sub-bingkai disejajarkan ke kisi bingkai; suntingan yang lebih pendek dari satu bingkai dilewati. |
| Klip video, gambar diam, dan audio | Didukung | Klip berbasis berkas mempertahankan pemangkasan, suntingan audio terpisah, pemilihan aliran, status aktif, dan pengelompokan video/audio. Trek audio dipisahkan berdasarkan jalur dan peran. |
| Referensi media dan proksi | Didukung | Menyelesaikan URL `file:` dan jalur relatif terhadap folder XML. Mengutamakan media asli dan beralih ke proksi jika tidak ada jalur asli. Berkas lokal luring mempertahankan jalurnya untuk penautan ulang. |
| Klip majemuk dan tersinkronisasi | Perkiraan | Diratakan menjadi klip yang dapat disunting di linimasa. Penyesuaian visual tingkat wadah diabaikan. |
| Klip multikamera | Perkiraan | Diratakan ke sudut pandang yang dipilih secara eksplisit. Klip tanpa pemilihan sudut pandang eksplisit dilewati. |
| Audisi | Perkiraan | Hanya klip aktif yang diimpor. |
| Penyesuaian spasial dan transformasi | Perkiraan | Pengaturan statis pas, isi, tidak ada, skala, posisi, jangkar, dan rotasi pada klip media. Animasi bingkai kunci disederhanakan menjadi nilai statis; penyesuaian pada wadah atau judul diabaikan. |
| Opasitas dan mode pencampuran | Perkiraan | Opasitas statis pada klip media dipertahankan; semua mode pencampuran menjadi Normal. |
| Volume klip dan kanal audio | Perkiraan | Volume dB statis (termasuk penguatan wadah) dipertahankan; audio dibisukan ketika semua kanal atau peran dinonaktifkan. Volume beranimasi disederhanakan menjadi nilai statis. |
| Subtitel dan judul | Perkiraan | Pengaturan waktu dan teks yang dapat disunting dipertahankan menggunakan gaya bawaan Shrimply (subtitel dikelompokkan berdasarkan peran; judul menjadi klip teks). Judul tanpa teks dilewati. |
| Penanda dan penanda bab | Perkiraan | Menjadi komentar beserta teks dan durasinya (setidaknya satu bingkai). |
| Transisi | Tidak diimpor | Menjadi potongan langsung. |
| Pengaturan ulang waktu (`timeMap`, `conform-rate`) | Tidak diimpor | Diabaikan. |
| Efek, masker, koreksi warna, generator, dan templat Motion | Tidak diimpor | Diabaikan. |
