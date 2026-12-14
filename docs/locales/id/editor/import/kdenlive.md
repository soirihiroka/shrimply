# Kdenlive

Membuka berkas `.kdenlive` mengonversi linimasa aktif menjadi proyek Shrimply
baru. Ini adalah konversi satu arah. Proses impor menggunakan jalur media asli
dan mengabaikan proksi. Lihat [Impor](../import.md#media-handling-on-import) untuk penanganan MKV dan WebM.

Hanya baris **Didukung** dan **Perkiraan** di bawah ini yang dikonversi; semua
lainnya diabaikan.

## Proyek dan linimasa

| Fitur Kdenlive | Status | Hasil yang Anda dapatkan |
| --- | --- | --- |
| Laju bingkai dan ukuran kanvas | Didukung | Diambil dari profil proyek. |
| Aspek piksel, mode pindai, metadata warna, nama profil, dan pengaturan audio | Tidak diimpor | Shrimply mempertahankan nilai bawaannya sendiri. |
| Nama proyek | Perkiraan | Nama berkas `.kdenlive`. Judul proyek Kdenlive diabaikan. |
| Urutan trek video dan audio | Didukung | Trek hitam dan trek pratinjau linimasa dibuang. |
| Status aktif trek | Didukung | Pengaturan sembunyi Kdenlive (audio, video, atau keduanya) menjadi status nyala/mati trek. |
| Nama trek, kunci, tinggi, penciutan, penargetan, dan efek trek | Tidak diimpor | Dibuang. |
| Celah, posisi klip, pemangkasan masuk/keluar, dan durasi sumber | Didukung | Posisi, celah, dan pemangkasan mengikuti laju bingkai proyek. |
| Kedua lajur dari satu trek Kdenlive | Perkiraan | Setiap lajur yang tidak kosong menjadi trek tersendiri. Campuran antar-lajur dibuang. |
| Sekuens bersarang | Perkiraan | Sekuens yang digunakan di linimasa menjadi sekuens terlipat. Sekuens bin yang tidak digunakan, serta subtitel di dalam sekuens bersarang, tidak disertakan. |
| Campuran, crossfade, wipe, dan komposisi | Tidak diimpor | Dibuang. |
| Penanda linimasa dan penanda klip | Perkiraan | Menjadi komentar beserta teksnya. Panjang rentang dipertahankan. Penanda titik menjadi komentar satu bingkai. Penanda klip mengikuti pemangkasan dan kecepatan salinan tersebut, termasuk pemutaran mundur. Penanda di dalam sekuens bersarang ditampilkan pada linimasa aktif. Komentar yang tumpang tindih ditempatkan di trek terpisah. Klip yang berisi audio sekaligus video menghasilkan satu komentar. Warna kategori menggunakan palet Shrimply. Komentar tidak ikut berpindah jika Anda menyunting klip sumber di kemudian hari. |
| Grup klip, zona, catatan, folder bin, gambar mini, dan klip bin yang tidak digunakan | Tidak diimpor | Dibuang. |
| Panduan pratinjau dan status UI editor | Tidak diimpor | Dibuang. |

## Media dan generator

| Sumber Kdenlive | Status | Hasil yang Anda dapatkan |
| --- | --- | --- |
| Berkas video dan audio | Didukung | Diimpor dengan aliran video atau audio yang dipilih. Pemutaran tetap bergantung pada dukungan media Shrimply. |
| JPEG, PNG, WebP, BMP, TIFF, GIF, SVG, dan PDF | Didukung | Diimpor sebagai gambar. Berkas PDF menggunakan halaman pertamanya. |
| Gambar berlapis Krita dan PSD | Didukung | Lapisan ikut diimpor. Penskalaan menggunakan nearest-neighbor. |
| Kecepatan konstan, pemutaran mundur, dan penjagaan nada | Didukung | Kecepatan, pemutaran mundur, dan kunci nada dipertahankan, termasuk pemangkasan yang dibalik. |
| Kecepatan variabel (pemetaan ulang waktu) | Tidak diimpor | Speed ramp tidak disertakan. |
| Dimensi sumber, pilihan aliran, dan rotasi media | Didukung | Diimpor jika berkas menyimpannya. |
| Proksi | Perkiraan | Berkas asli yang digunakan. Proksi diabaikan. |
| Warna solid | Didukung | Diimpor sebagai latar belakang solid, termasuk transparansi. |
| Bilah warna | Perkiraan | Diimpor sebagai Pola Uji statis milik Shrimply. Gaya bilah Kdenlive tidak cocok, sehingga gaya yang dipilih dibuang. |
| Derau putih | Perkiraan | Diimpor sebagai video dan audio derau putih Shrimply. Pola derau dan citra stereo tidak direproduksi, dan awal yang dipangkas bisa meleset. |
| Penghitung, termasuk bunyi bipnya | Perkiraan | Arah, gaya teks, penghitungan drop-frame, pemangkasan, dan latar belakang abu-abu menjadi teks animasi. Nada bip menjadi klip sinus 1 kHz satu bingkai terpisah. Jenis huruf dapat berbeda. Lingkaran, garis bidik, dan sapuan latar belakang jam tidak disertakan. |
| Generator lain dan daftar putar | Tidak diimpor | Dibiarkan sebagai jalur media yang mungkin tidak dapat diputar Shrimply. |
| Klip judul dan templat judul | Tidak diimpor | Tidak disertakan. |
| Sekuens gambar dan tayangan slide | Tidak diimpor | Pengaturan waktu tayangan slide tidak disertakan. |
| Penampung media hilang | Tidak diimpor | Tetap hilang. Shrimply mempertahankan jalur yang tersimpan. |

Klip bilah warna, derau putih, dan penghitung biasanya disimpan dalam berkas
`.mlt` terpisah di sebelah proyek. Berkas-berkas tersebut harus dapat dibaca selama
proses impor. Setelah konversi, item Shrimply tidak lagi memerlukan berkas generator tersebut.

## Efek video

Hanya efek yang aktif pada klip linimasa yang diimpor. Efek pada klip bin,
trek, atau sekuens dilewati.

| Efek Kdenlive | Status | Hasil yang Anda dapatkan |
| --- | --- | --- |
| Transformasi | Perkiraan | Posisi, skala, rotasi, titik jangkar, opasitas, beserta keyframe-nya ikut terbawa, termasuk skala non-seragam. Transformasi bertumpuk digabungkan. Kemiringan (shear), serta pemotongan di tengah tumpukan, dapat meleset. |
| Mode campuran Normal dan Screen | Didukung | Mode campuran lainnya menjadi Normal. |
| Pangkas (Crop) | Perkiraan | Pemangkasan persegi panjang beranimasi ikut terbawa. Padding membulat, melingkar, atau berwarna menjadi persegi panjang polos. Pemangkasan setelah rotasi dapat mengikuti sumber sebelum dirotasi. |
| Buram Gaussian | Perkiraan | Pemburaman hanya warna, atau hanya alfa, dipertahankan. Pilihan kanal lainnya memburamkan seluruh gambar. |
| Kunci kroma | Perkiraan | Warna kunci dan varians (dipetakan ke kemiripan Shrimply, termasuk animasi) ikut terbawa. Warna kunci beranimasi menjadi satu warna saja. Pengaturan kunci lainnya menggunakan nilai bawaan Shrimply. |
| Saturasi | Didukung | Diimpor sebagai koreksi warna, termasuk animasi. |
| Pergeseran rona (Hue shift) | Didukung | Diimpor sebagai koreksi warna, termasuk animasi. |
| Lift / gamma / gain | Perkiraan | Kanal merah menjadi kecerahan, gamma, dan nilai (value). Perbedaan antar-kanal dibuang. |
| Fade dari atau ke hitam | Didukung | Diimpor sebagai fade masuk atau fade keluar klip. |
| Koreksi warna selektif | Tidak diimpor | Dibuang. |
| Semua efek video lainnya | Tidak diimpor | Dibuang. |

## Masker efek

| Masker Kdenlive | Status | Hasil yang Anda dapatkan |
| --- | --- | --- |
| Alpha Shapes persegi panjang dan elips | Perkiraan | Mencakup Crop, Gaussian Blur, Chroma Key, Saturation, Hue Shift, dan Lift / Gamma / Gain. Masker diterapkan pada setiap pengubah di dalam grup. |
| Bentuk masker lain, mode, grup bersarang, atau grup dengan efek lain | Tidak diimpor | Masker dan efek yang dikelompokkan tidak disertakan. |

## Efek audio

| Fitur audio Kdenlive | Status | Hasil yang Anda dapatkan |
| --- | --- | --- |
| Fade masuk dan fade keluar klip | Didukung | Diimpor sebagai fade audio. |
| Gain konstan | Didukung | Diimpor sebagai pengubah Gain dalam desibel. |
| Volume beranimasi | Didukung | Keyframe level menjadi pengubah Gain. |
| Semua efek audio lainnya | Tidak diimpor | Dibuang. |
| Efek audio trek dan pencampuran | Tidak diimpor | Tidak disertakan. Hanya efek pada klip yang diimpor. |

## Subtitel

| Fitur subtitel Kdenlive | Status | Hasil yang Anda dapatkan |
| --- | --- | --- |
| Subtitel pada sekuens aktif (ASS) | Perkiraan | Pengaturan waktu, teks, jeda baris, dan spasi tetap ikut terbawa. |
| Subtitel tersembunyi | Didukung | Trek subtitel yang tersembunyi tetap dinonaktifkan. |
| Font, garis tepi, posisi, dan gaya lainnya | Perkiraan | Diganti dengan satu subtitel rata tengah di bagian bawah. |
| Subtitel di sekuens bersarang, dan format subtitel lainnya | Tidak diimpor | Tidak disertakan. |

## Saat impor terhenti

Proses impor tidak menuliskan apa pun jika struktur proyek tidak valid, atau jika
efek yang didukung maupun berkas lampiran yang dibutuhkannya rusak formatnya.
Ini mencakup berkas proyek yang rusak, laju bingkai atau linimasa yang hilang,
nilai yang tidak valid pada efek yang didukung, serta PDF, gambar berlapis,
berkas subtitel, atau berkas generator yang tidak dapat dibaca.

Sumber MKV dan WebM yang hilang akan menghentikan impor. Media hilang lainnya
dapat tetap luring selama impor dan akan tampak sebagai media hilang saat diputar.
