# Google AI

Hubungkan kunci API Google AI untuk menjalankan klip Pembuatan Video dan
Pembuatan Audio berbasis cloud tanpa menghosting
[Server Komputasi](../../servers/compute-server.md) lokal. Untuk ucapan,
segmentasi, pelacakan kamera 3D, OCR, dan pembuatan lokal yang dihosting sendiri,
lihat [AI Lokal](local-ai.md).

## Mengonfigurasi kunci API

Buka **Pengaturan → Integrasi → Google AI** lalu tempel kunci API Google AI,
atau atur variabel lingkungan `GEMINI_API_KEY` sebelum menjalankan Shrimply.
Setelah kunci dikonfigurasi, Shrimply secara otomatis memeriksa model pembuatan
video dan audio Google AI yang tersedia.

## Pembuatan video dan audio

Pada trek video atau audio, pilih **Tambah → Tambah klip… → Pembuatan Video**
atau **Pembuatan Audio**. Pilih model Google AI di tab Efek pada Inspektor,
masukkan prompt Anda beserta klip media referensi apa pun, lalu klik **Buat**
(**Hasilkan Ulang** menggantikan klip yang dihasilkan).
