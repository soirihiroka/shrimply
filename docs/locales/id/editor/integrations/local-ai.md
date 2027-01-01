# AI Lokal

Shrimply berjalan secara lokal tanpa mengaktifkan layanan AI apa pun. Alat
opsional untuk ucapan, pembuatan media, segmentasi, pelacakan kamera, dan OCR
berjalan di [Server Komputasi](../../servers/compute-server.md) yang dihosting
sendiri. Untuk pembuatan video dan audio berbasis cloud tanpa menghosting server
GPU, lihat [Google AI](google-ai.md).

## Menghubungkan Server Inferensi

Jalankan [Server Komputasi](../../servers/compute-server.md) lalu tambahkan
URL-nya (seperti `http://127.0.0.1:27487`) di **Pengaturan → Server → Server
Inferensi**, kemudian pilih perangkat aktif di bawah **Komputasi**.

## Ucapan dan suara

| Alat | Cara menggunakannya | Backend |
| --- | --- | --- |
| Transkripsi | Klik kanan klip audio atau trek audio di linimasa lalu pilih **Transkripsikan** untuk membuat [takarir](../media.md#captions) berwaktu. | Server Inferensi (CUDA atau CPU) |
| Teks ke Ucapan | Pada trek audio, pilih **Tambah → Tambah klip… → Teks ke Suara**, pilih model dan klip referensi opsional di Efek, lalu klik **Buat**. | Server Inferensi (CUDA atau CPU) |
| Buat Ucapan | Pilih klip takarir (atau klik kanan trek takarir) lalu pilih **Hasilkan Ucapan** untuk menyintesis audio yang sesuai dengan durasi setiap takarir. | Server Inferensi (CUDA atau CPU) |
| Ubah Suara | Tambahkan [modifier](../effects.md#modifier-catalog) audio Ubah Suara ke klip audio lalu pilih model suara Pneuma. | Server Inferensi (CUDA atau CPU) |

## Pembuatan video dan audio

Pada trek video atau audio, pilih **Tambah → Tambah klip… → Pembuatan Video**
atau **Pembuatan Audio**. Pilih model Server Inferensi (CUDA) di tab Efek pada
Inspektor, masukkan prompt Anda beserta klip media referensi apa pun, lalu klik
**Buat** (**Hasilkan Ulang** menggantikan klip yang dihasilkan).

## Segmentasi, pelacakan, dan OCR

| Alat | Cara menggunakannya | Backend |
| --- | --- | --- |
| Segment Anything 2 | Tambahkan [modifier](../effects.md#three-ways-to-mask) raster Segment Anything 2 (atau Isi Transparan), letakkan titik latar depan/latar belakang atau kotak pada kanvas pratinjau, lalu klik **Analisis**. | Server Inferensi (CUDA atau CPU) |
| Pelacakan Kamera 3D | Pada [Adegan 3D, `.obj`, atau klip Gaussian Splatting](../media.md#3d-content), ubah **Sumber kamera** dari Kustom ke trek visual, pilih COLMAP atau VGGT-SLAM, lalu klik **Analisis**. | Server Inferensi (COLMAP: CUDA/CPU; VGGT-SLAM: CUDA) |
| Pemilihan Teks Pratinjau | Jeda pemutaran, klik Pemilihan Teks pada [bilah kiri Pratinjau](../index.md#preview-tool-rail), lalu seret melintasi teks pada bingkai video untuk menyalinnya (<kbd>Ctrl+C</kbd> / <kbd>⌘C</kbd>). | Server Inferensi (CUDA atau CPU) |
