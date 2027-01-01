# Integrasi

Konfigurasikan aplikasi eksternal, backend AI, dekoder RAW kamera, dan pelengkapan kode di bawah **Pengaturan → Integrasi** (untuk menginstal `shrimply` dan `ebi` di `PATH` Anda, lihat [CLI](cli.md)):

- [Tempel tautan media](media.md#pasting-media-links) memungkinkan Anda mengimpor dari YouTube dan X dengan yt-dlp, atau mengimpor tautan file Pixabay langsung.
- [Blender](integrations/blender.md): render adegan `.blend` langsung di track video dan pilih adegan, view layer, serta kamera di Inspektor (hanya proyek desktop lokal; tidak kompatibel dengan [Project Server](../servers/project-server.md)).
- [Manim](integrations/manim.md): jalankan adegan Python ManimGL di timeline dan tampilkan parameter sebagai kontrol Inspektor (hanya proyek desktop lokal; tidak kompatibel dengan [Project Server](../servers/project-server.md)).
- [Kodek Nonfree](integrations/nonfree-codecs.md): dekode klip RED R3D (`.r3d`) dan Blackmagic RAW (`.braw`) di desktop.
- [AI Lokal](integrations/local-ai.md): transkripsi dan sintesis ucapan, konversi suara, pembuatan video dan audio, segmentasi SAM 2, pelacakan kamera 3D, dan OCR pratinjau melalui [Inference Server](../servers/compute-server.md) yang dihosting sendiri.
- [Google AI](integrations/google-ai.md): pembuatan video dan audio cloud menggunakan kunci API Google AI.
- [GitHub Copilot](integrations/copilot.md): pelengkapan sebaris untuk [ekspresi properti](../ebi/expressions.md) dan file `.ebi` di editor Sumber.

## Kepercayaan sumber

Berkas Blender dan Manim mengeksekusi kode di bawah akun pengguna Anda, sehingga
Shrimply meminta persetujuan sebelum memeriksa atau merender jalur yang belum
dipercaya:

- **Percayai N berkas** menyetujui jalur berkas persis tersebut untuk penyuntingan berikutnya.
- **Percayai N folder** menyetujui segala sesuatu di bawah folder tersebut, termasuk berkas yang baru dibuat.

Persetujuan disimpan di **Pengaturan → Kepercayaan** (Sumber Tepercaya), bukan
di dalam berkas proyek `.shrimplydb`; memindahkan berkas keluar dari jalur tepercaya
akan memunculkan konfirmasi lagi. Kepercayaan berlaku untuk apa pun yang diimpor
atau dijalankan oleh berkas tersebut. Ini bukanlah sandbox, jadi hanya setujui
berkas yang Anda kendalikan atau percayai.

Adegan [Ebi](../ebi/quickstart.md) (`.ebi`) berjalan di dalam interpreter Ebi
yang terbatas tanpa mengeksekusi program eksternal.
