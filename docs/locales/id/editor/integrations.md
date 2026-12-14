# Integrasi

Shrimply terintegrasi dengan aplikasi eksternal, kodek, dan alat pengembang
yang dikonfigurasi di bawah **Pengaturan → Integrasi**:

- **[Blender](integrations/blender.md)** — merender adegan `.blend` langsung di linimasa.
- **[Manim](integrations/manim.md)** — menjalankan adegan Python ManimGL dan mengekspos parameter di inspektor.
- **[Kodek Nonfree](integrations/nonfree-codecs.md)** — mendekode klip Blackmagic RAW (`.braw`) dan RED (`.r3d`).
- **[GitHub Copilot](integrations/copilot.md)** — saran sebaris untuk ekspresi properti dan berkas Ebi mandiri di tab Kode.
- **[CLI](cli.md)** — memasang perintah `shrimply` dan `ebi` ke `PATH` Anda.

## Kepercayaan sumber

Berkas Blender dan Manim dapat mengeksekusi kode sembarang sebagai akun
pengguna Anda. Shrimply akan meminta konfirmasi sebelum memeriksa atau
merender berkas yang belum Anda setujui. Pilihannya adalah **Batal**,
**Percayai N berkas**, dan **Percayai N folder**.

- **Percayai N berkas** mencakup penyuntingan berikutnya pada jalur persis tersebut.
- **Percayai N folder** mencakup segala sesuatu di bawah folder tersebut, termasuk berkas baru.

Persetujuan disimpan di **Pengaturan → Sumber Tepercaya**, bukan di dalam
berkas proyek. Memindahkan berkas keluar dari jalur tepercaya akan memicu
permintaan konfirmasi lagi.

Kepercayaan berlaku untuk apa pun yang diimpor atau dijalankan oleh berkas
tersebut—ini bukanlah sebuah sandbox. Hanya setujui berkas yang Anda kendalikan
atau yang pembuatnya Anda percayai.

Adegan [Ebi](../ebi/quickstart.md) (`.ebi`) berjalan di dalam kompilator Ebi
yang terbatas dan tidak mengeksekusi program eksternal sembarang.
