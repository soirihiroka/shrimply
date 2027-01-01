# CMX 3600 EDL

Shrimply mengekspor CMX 3600 Edit Decision List (`.edl`) untuk alur kerja
conform dan gradasi warna tradisional. Shrimply tidak mengimpor berkas `.edl`.
Lihat [Pertukaran Linimasa](../interchange.md#media-handling) untuk persyaratan
jalur media lokal.

## Ekspor

Pilih **CMX 3600 EDL (`.edl`)** di bawah **Ekspor → Jenis berkas**. Memerlukan
satu trek video aktif dengan media lokal, hingga 999 peristiwa, dan laju
bingkai 23.976, 24, 25, 29.97, atau 30 fps (timecode non-drop di bawah 24 jam).

| Fitur Shrimply | Status | Isi berkas EDL |
| --- | --- | --- |
| Satu trek video aktif | Didukung | Satu trek video (`V`) dengan nomor peristiwa berurutan (`001`–`999`). Beberapa trek atau trek audio ditolak—gunakan `.xml`, `.fcpxml`, `.kdenlive`, atau `.otio` sebagai gantinya. |
| Potongan, celah, dan pemangkasan sumber | Didukung | Timecode masuk/keluar sumber dan rekam ditambah komentar `* FROM CLIP NAME:` dan URL berkas `* FROM CLIP:`. |
| Dissolve potongan | Perkiraan | Transisi di antara klip yang bersentuhan diekspor sebagai kode suntingan dissolve (`D`) dengan durasi bingkai. |
| Kecepatan maju konstan | Perkiraan | Kecepatan maju konstan selain 1× diekspor sebagai entri memori gerak `M2`. Kecepatan mundur, beku, dan speed ramp variabel ditolak. |
| Komentar linimasa dan penanda klip | Perkiraan | Diekspor sebagai komentar `* LOC:` dengan timecode, nama warna, dan teks. |
| Trek atau klip nonaktif | Tidak diekspor | Dilewati. |
| Trek audio, aliran alternatif, transformasi, opasitas, efek, generator, judul, takarir, dan sekuens terlipat | Tidak diekspor | Diabaikan (atau ditolak untuk aliran alternatif); gunakan `.fcpxml`, `.xml`, `.kdenlive`, atau `.otio` untuk linimasa yang lebih kaya. |
