# DaVinci Resolve

Shrimply mengimpor proyek DaVinci Resolve asli (`.drp`, diekspor dari Project
Manager) dan linimasa (`.drt`, diekspor dari linimasa yang dipilih). Untuk
kesetiaan efek, penanda, dan kecepatan yang lebih luas—atau untuk mengekspor
suntingan kembali ke DaVinci Resolve—gunakan
[OpenTimelineIO](otio.md) (`.otio`),
[Final Cut Pro XML](final-cut-pro.md) (`.fcpxml`),
[Final Cut Pro 7 XML](premiere.md) (`.xml`), atau
[CMX 3600 EDL](edl.md) (`.edl`). Lihat
[Pertukaran Linimasa](../interchange.md#media-handling) untuk penanganan jalur
media dan MKV/WebM.

## Impor (`.drp` / `.drt`)

Hanya baris **Didukung** dan **Perkiraan** di bawah ini yang dikonversi; semua
yang lain diabaikan.

| Fitur DaVinci Resolve | Status | Yang Anda dapatkan |
| --- | --- | --- |
| Pemilihan linimasa | Perkiraan | Menggunakan linimasa aktif jika teridentifikasi, atau linimasa pertama jika tidak. Ekspor berkas `.drt` satu per satu untuk mengimpor linimasa lainnya. |
| Nama proyek, laju bingkai, dan ukuran kanvas | Didukung | Diambil dari linimasa (nama proyek kembali menggunakan nama proyek Resolve jika tidak ada). |
| Trek video dan audio | Didukung | Diimpor secara berurutan. |
| Penanda trek (visibilitas, bisu, kunci, perutean) | Tidak diimpor | Diabaikan. |
| Klip, posisi potongan, celah, pemangkasan, dan status aktif klip | Didukung | Posisi relatif terhadap awal linimasa, pemangkasan sumber, indeks aliran, laju bingkai media, dan status aktif klip dipertahankan. |
| Klip yang tumpang tindih | Perkiraan | Dipindahkan ke trek yang berdekatan. |
| Referensi media berbasis berkas | Didukung | Jalur lokal diselesaikan dan berkas luring mempertahankan jalurnya untuk penautan ulang. Klip tanpa sumber berbasis berkas dilewati. |
| Klip majemuk dan linimasa bersarang | Perkiraan | Menjadi sekuens terlipat. Linimasa bersarang dengan laju bingkai atau ukuran kanvas berbeda disesuaikan dengan proyek induknya; klip yang lebih pendek dari satu bingkai keluaran setelah penyesuaian dilewati. |
| Transisi (`Sm2TiTransition`) | Perkiraan | Transisi video dan audio di antara klip yang bersentuhan menjadi transisi potongan Shrimply yang sesuai; transisi tepi menjadi pudar intro atau outro. |
| Subtitel (`SubtitleTrackVec`) | Perkiraan | Item subtitel teks biasa diimpor sebagai takarir Shrimply dengan gaya bawaan; item subtitel yang tidak dapat dibaca dilewati. |
| Pengaturan ulang waktu dan perubahan kecepatan | Tidak diimpor | Diabaikan; klip diputar dengan kecepatan normal. Ekspor `.otio` atau `.fcpxml` dari Resolve untuk mentransfer perubahan kecepatan. |
| Efek, judul dan komposisi Fusion, serta gradasi warna | Tidak diimpor | Diabaikan. |
| Penanda klip | Tidak diimpor | Diabaikan. Ekspor `.otio`, `.fcpxml`, atau `.xml` dari Resolve untuk mentransfer penanda. |
| Efek dan perutean audio Fairlight | Tidak diimpor | Diabaikan. |

## Ekspor ke DaVinci Resolve

Shrimply tidak menulis basis data `.drp` atau `.drt` asli. Untuk mengirim
linimasa Shrimply ke DaVinci Resolve, ekspor salah satu format pertukaran yang
didukung Resolve di bawah **Ekspor → Jenis berkas**:

- **[Final Cut Pro XML](final-cut-pro.md)** (`.fcpxml`) — Kesetiaan keseluruhan
  terbaik untuk keyframe, transformasi, pangkas, mode pencampuran, pengaturan
  ulang waktu, judul, subtitel, dan efek umum.
- **[Final Cut Pro 7 XML](premiere.md)** (`.xml`) — Alternatif yang baik untuk
  linimasa bilangan bulat atau NTSC dengan grup A/V tertaut dan keyframe.
- **[OpenTimelineIO](otio.md)** (`.otio`) — Struktur suntingan yang bersih,
  sekuens terlipat, kecepatan konstan, dan penanda.
- **[CMX 3600 EDL](edl.md)** (`.edl`) — Potongan satu trek, larut (dissolve),
  dan penanda untuk alur kerja conform tradisional.
