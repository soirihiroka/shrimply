# Adobe Premiere Pro

Buka proyek Premiere Pro (`.prproj`) atau ekspor XML Final Cut Pro 7 lawas
(`.xml`, root `xmeml`). Untuk XML, pilih sekuens di Premiere Pro lalu pilih
**File → Export → Final Cut Pro XML** (lihat
[panduan ekspor XML Adobe](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html)).
Ekspor `xmeml` lawas dari editor lain, termasuk DaVinci Resolve, mengikuti
aturan konversi yang sama. Lihat [Impor](../import.md#media-handling-on-import) untuk
penanganan MKV dan WebM.

Hanya baris **Didukung** dan **Perkiraan** di bawah ini yang dikonversi;
selebihnya diabaikan.

| Fitur Premiere Pro | Status | Hasil yang Anda dapatkan |
| --- | --- | --- |
| Pemilihan sekuens | Perkiraan | Hanya sekuens pertama dalam berkas yang diimpor. Ekspor satu sekuens ke XML untuk memilih yang lain. |
| Nama proyek, frame rate, dan ukuran kanvas | Didukung | Diambil dari sekuens. Menggunakan ukuran kanvas bawaan Shrimply jika dimensi tidak ada. |
| Trek video dan audio | Didukung | Urutan trek dan status aktif/bisu dipertahankan. |
| Trek stereo terpisah (`.xml`) | Didukung | Trek saluran stereo berpasangan yang diekspor oleh Premiere digabungkan kembali menjadi satu trek. |
| Klip, potongan, celah, pemangkasan, dan status aktif klip | Didukung | Klip video, gambar, dan audio berbasis berkas mempertahankan rentang linimasa, pemangkasan sumber, durasi, dan status aktif/bisu. |
| Klip tumpang tindih | Perkiraan | Dipindahkan ke trek yang berdekatan. |
| Jalur media lokal | Didukung | Diselesaikan dari proyek atau XML. `.prproj` asli juga menggunakan jalur relatif tersimpan sebagai cadangan saat proyek dan media dipindahkan bersama. Berkas luring mempertahankan jalurnya untuk ditautkan ulang. |
| Kecepatan pemutaran maju konstan | Perkiraan | Dipertahankan di `.prproj` asli; dihilangkan di `.xml`. |
| Transisi | Tidak diimpor | Menjadi potongan langsung. `.xml` memulihkan posisi potongan di sekitar transisi dari perataan transisi. |
| Kecepatan mundur, freeze frame, dan time remapping | Tidak diimpor | Dihilangkan. |
| Trek data dan subtitel | Tidak diimpor | Dihilangkan. |
| Sekuens bersarang dan klip multikamera | Tidak diimpor | Dihilangkan. |
| Generator, judul, dan grafis | Tidak diimpor | Dihilangkan. |
| Efek, keyframe, penanda, dan perutean mixer | Tidak diimpor | Dihilangkan. |
