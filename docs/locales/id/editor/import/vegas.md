# VEGAS Pro

Buka proyek Sony atau MAGIX VEGAS Pro (`.veg`) bersama media sumbernya. Jika
Anda memindahkan proyek dari Windows, simpan berkas media di folder yang sama
secara relatif terhadap berkas `.veg`. Lihat
[Impor](../import.md#media-handling-on-import) untuk penanganan MKV dan WebM.

Hanya baris **Didukung** dan **Perkiraan** di bawah ini yang dikonversi;
selebihnya diabaikan. Proyek harus berisi setidaknya satu peristiwa berbasis
berkas yang didukung agar dapat dikonversi.

| Fitur VEGAS Pro | Status | Hasil yang Anda dapatkan |
| --- | --- | --- |
| Ukuran kanvas dan frame rate | Didukung | Diambil dari pengaturan proyek VEGAS; batas peristiwa menempel ke kisi bingkai proyek. |
| Trek video dan audio | Didukung | Urutan trek dan status bisu trek dipertahankan. |
| Peristiwa yang tumpang tindih pada satu trek | Perkiraan | Ditempatkan ke trek yang berdekatan. |
| Peristiwa video, audio, dan gambar diam berbasis berkas | Didukung | Potongan, pemangkasan, take aktif, dan grup peristiwa ikut terbawa; saluran surround yang dikelompokkan berbagi satu klip audio. |
| Kecepatan pemutaran dan subklip terbalik | Perkiraan | Dikonversi; periksa batas subklip yang diubah kecepatannya atau dibalik terhadap linimasa aslinya. |
| Opasitas peristiwa, gain, dan pudar tepi | Perkiraan | Dikonversi; periksa level dan kurva pudar terhadap campuran aslinya. |
| Penanda dan wilayah | Perkiraan | Menjadi komentar linimasa yang mempertahankan teks dan rentang. |
| Judul, media yang dihasilkan, dan proyek `.veg` bersarang | Tidak diimpor | Dilewati; render menjadi berkas media di VEGAS sebelum mengonversi. |
| Pan/crop, gerakan trek, efek, pengulangan, amplop, dan perutean mixer | Tidak diimpor | Dihilangkan; render peristiwa yang sarat efek di VEGAS sebelum mengonversi. |
