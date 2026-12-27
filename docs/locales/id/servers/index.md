# Server

Shrimply mengedit dan mengekspor secara lokal tanpa server. Dua server opsional
yang di-host sendiri, keduanya dikonfigurasi di **Pengaturan → Server**,
menambahkan pengeditan bersama dan inferensi GPU jarak jauh.

| Server | Bagian pengaturan | Tujuan | Port default | Masuk |
| --- | --- | --- | --- | --- |
| [Server Proyek](project-server.md) | Server Proyek | Proyek bersama, riwayat revisi, media tersinkronisasi, dan relai tangkapan langsung | `27486` | Nama pengguna dan kata sandi |
| [Server Komputasi](compute-server.md) | Server Inferensi | Ucapan-ke-teks, teks-ke-ucapan, konversi suara, OCR pratinjau, segmentasi SAM 2, pelacakan kamera 3D, dan pembuatan video | `27487` | Tidak ada (jaringan tepercaya atau proksi) |

## Server mana yang perlu dijalankan

- Pengeditan lokal mandiri tidak memerlukan salah satu server pun.
- Jalankan [Server Proyek](project-server.md) untuk berkolaborasi di linimasa
  bersama, menyinkronkan media antar perangkat, atau mengelola revisi proyek
  melalui [CLI](../editor/cli.md).
- Jalankan [Server Komputasi](compute-server.md) pada mesin Linux x86-64
  (dengan GPU NVIDIA untuk model CUDA, atau hanya CPU untuk model yang didukung)
  dan tambahkan di **Pengaturan → Server → Server Inferensi**. Untuk pembuatan
  video dan audio berbasis cloud tanpa menghosting server, gunakan
  [kunci API Google AI](../editor/integrations/google-ai.md).

Untuk membangun atau menjalankan salah satu server dari kode sumber, lihat
[Pengembangan Server](development.md).
