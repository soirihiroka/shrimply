# Integrasi

Konfigurasikan aplikasi eksternal, backend AI, dekoder RAW kamera, dan
pelengkapan kode di bawah **Pengaturan → Integrasi** (untuk memasang `shrimply`
dan `ebi` ke `PATH` Anda, lihat [CLI](cli.md)):

- [Blender](integrations/blender.md): merender adegan `.blend` langsung di trek video serta memilih adegan, lapisan tampilan, dan kamera di Inspektor.
- [Manim](integrations/manim.md): menjalankan adegan Python ManimGL di linimasa dan menampilkan parameter sebagai kontrol Inspektor.
- [Kodek Tidak Bebas](integrations/nonfree-codecs.md): mendekode klip RED R3D (`.r3d`) dan Blackmagic RAW (`.braw`) di desktop.
- [AI Lokal](integrations/local-ai.md): transkripsi dan sintesis ucapan, konversi suara, pembuatan video dan audio, segmentasi SAM 2, pelacakan kamera 3D, dan OCR pratinjau melalui [Server Inferensi](../servers/compute-server.md) yang dihosting sendiri.
- [Google AI](integrations/google-ai.md): pembuatan video dan audio berbasis cloud menggunakan kunci API Google AI.
- [GitHub Copilot](integrations/copilot.md): pelengkapan sebaris untuk [ekspresi properti](../ebi/expressions.md) dan berkas `.ebi` di editor Sumber.

## Kepercayaan sumber

Berkas Blender dan Manim mengeksekusi kode di bawah akun pengguna Anda, sehingga
Shrimply meminta persetujuan sebelum memeriksa atau merender jalur yang belum
dipercaya:

- **Percayai N berkas** menyetujui jalur berkas persis tersebut untuk penyuntingan berikutnya.
- **Percayai N folder** menyetujui segala sesuatu di bawah folder tersebut, termasuk berkas yang baru dibuat.

Persetujuan disimpan di **Pengaturan → Kepercayaan** (Sumber Tepercaya), bukan
di dalam berkas proyek `.shrimp`; memindahkan berkas keluar dari jalur tepercaya
akan memunculkan konfirmasi lagi. Kepercayaan berlaku untuk apa pun yang diimpor
atau dijalankan oleh berkas tersebut. Ini bukanlah sandbox, jadi hanya setujui
berkas yang Anda kendalikan atau percayai.

Adegan [Ebi](../ebi/quickstart.md) (`.ebi`) berjalan di dalam interpreter Ebi
yang terbatas tanpa mengeksekusi program eksternal.
