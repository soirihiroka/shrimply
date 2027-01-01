# Web (Eksperimental)

Editor web bersifat eksperimental dan tidak disarankan untuk pekerjaan nyata. Gunakan build native untuk proyek sungguhan.

## Persyaratan

- Peramban desktop dengan WebGPU, WebCodecs, dan akselerasi perangkat keras yang aktif (seperti Chrome atau Edge).

## Buka di peramban

Buka [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) (Tumbleweed) atau [dev.shrimply.pages.dev/editor](https://dev.shrimply.pages.dev/editor/) (Dev) untuk mencoba Shrimply di browser Anda tanpa menginstal apa pun.

Untuk memilih GPU diskret atau terintegrasi pada sistem multi-GPU, buka **Pengaturan → Performa**, ubah preferensi daya WebGPU (Performa tinggi, Bawaan peramban, atau Daya rendah), lalu muat ulang tab.

## Menyimpan proyek

- **Peramban ini** (bawaan) menyimpan proyek di dalam profil peramban Anda saat ini agar dapat dibuka kembali pada kunjungan berikutnya. Menghapus data situs akan menghapus proyek yang tersimpan di peramban.
- **Berkas lokal** membaca dan menulis berkas `.shrimp` di disk pada peramban yang mendukung akses berkas asli.
- **Server Proyek** membuka proyek bersama saat terhubung ke [Server Proyek](../servers/project-server.md) di **Pengaturan → Server → Server Proyek**.

Pilih **Simpan Sebagai** untuk mengunduh salinan cadangan `.shrimp` ke disk, dan simpan berkas media sumber Anda agar dapat ditautkan ulang jika Anda berganti peramban atau perangkat.

## Fitur khusus desktop

- Alat proses eksternal ([Blender](integrations/blender.md), [Manim](integrations/manim.md), [Kodek Tidak Bebas](integrations/nonfree-codecs.md), [GitHub Copilot](integrations/copilot.md), [CLI](cli.md), dan **Hapus Bagian Hening**) memerlukan instalasi desktop.
- Enkoder video WebCodecs peramban tidak mengekspor trek video transparan (gunakan GIF atau APNG untuk transparansi, atau ekspor di desktop).
