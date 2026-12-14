# DaVinci Resolve

Buka proyek DaVinci Resolve (`.drp`, diekspor dari Project Manager) atau
linimasa (`.drt`, diekspor dari linimasa yang dipilih). Untuk ekspor linimasa
alternatif dari Resolve, Shrimply juga menerima
[OpenTimelineIO](otio.md) (`.otio`),
[Final Cut Pro XML](final-cut-pro.md) (`.fcpxml`), dan
[Final Cut Pro 7 XML lama](premiere.md) (`.xml`). Lihat
[Impor](../import.md#media-handling-on-import) untuk penanganan MKV dan WebM.

Hanya baris **Didukung** dan **Perkiraan** di bawah ini yang dikonversi; semua
yang lain diabaikan.

| Fitur DaVinci Resolve | Status | Yang Anda dapatkan |
| --- | --- | --- |
| Pemilihan linimasa | Perkiraan | Menggunakan linimasa aktif jika teridentifikasi, atau linimasa pertama jika tidak. Ekspor berkas `.drt` satu per satu untuk mengimpor linimasa lainnya. |
| Nama proyek, laju bingkai, dan ukuran kanvas | Didukung | Diambil dari linimasa (nama proyek kembali menggunakan nama proyek Resolve jika tidak ada). |
| Trek video dan audio | Didukung | Diimpor secara berurutan. |
| Penanda trek (visibilitas, bisu, kunci, perutean) | Tidak diimpor | Diabaikan. |
| Klip, posisi potongan, celah, dan pemangkasan sumber | Didukung | Posisi relatif terhadap awal linimasa, pemangkasan sumber, indeks aliran, dan laju bingkai media dipertahankan. |
| Klip yang tumpang tindih | Perkiraan | Dipindahkan ke trek yang berdekatan. |
| Referensi media berbasis berkas | Didukung | Jalur lokal diselesaikan dan berkas luring mempertahankan jalurnya untuk penautan ulang. Klip tanpa sumber berbasis berkas dilewati. |
| Klip majemuk dan linimasa bersarang | Perkiraan | Menjadi sekuens terlipat. Linimasa bersarang dengan laju bingkai atau ukuran kanvas berbeda disesuaikan dengan proyek induknya; klip yang lebih pendek dari satu bingkai keluaran setelah penyesuaian dilewati. |
| Pengaturan ulang waktu dan perubahan kecepatan | Tidak diimpor | Diabaikan; klip diputar dengan kecepatan normal. |
| Transisi dan item linimasa non-klip | Tidak diimpor | Diabaikan. |
| Efek, judul dan komposisi Fusion, serta gradasi warna | Tidak diimpor | Diabaikan. |
| Subtitel | Tidak diimpor | Diabaikan. |
| Penanda klip | Tidak diimpor | Diabaikan. |
| Efek dan perutean audio Fairlight | Tidak diimpor | Diabaikan. |
