# Kodek Tidak Bebas

Versi Linux, macOS, dan Windows dapat membuka klip RED R3D (`.r3d`) dan
Blackmagic RAW (`.braw`) lokal melalui proses pekerja kodek terisolasi dan
adaptor vendor yang sesuai. Editor tetap mempertahankan jalur FFmpeg standarnya dan dibangun
tanpa SDK vendor.

## RED R3D dan Blackmagic RAW

| Format | Ketersediaan | Penyiapan |
| --- | --- | --- |
| RED R3D (`.r3d`) | Flatpak Linux x86-64, aplikasi macOS Apple Silicon, ZIP Windows x86-64 | Disertakan dengan biner pekerja. Buka **Pengaturan → Integrasi → Kodek Tidak Bebas** untuk meninjau perjanjian pengguna akhir dan mengunduh adaptor serta pustaka runtime, lalu aktifkan atau nonaktifkan pendekodean untuk klip baru. |
| Blackmagic RAW (`.braw`) dan build kustom | Build dari kode sumber | Bangun pekerja dan adaptor vendor bersama SDK vendor, lalu arahkan `SHRIMPLY_BRAW_WORKER` atau `SHRIMPLY_RED_WORKER` ke berkas eksekusi pekerja. Lihat [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) untuk flag build, versi SDK, dan detail pemaketan. |

## Transportasi bingkai

Setiap klip RAW yang terbuka berjalan di proses pekerjanya sendiri. Bingkai CPU RGB48 yang telah didekode
ditransfer melalui memori bersama menggunakan sampel iceoryx2 pinjaman tanpa salinan
tambahan. Di Linux dengan adaptor CUDA opsional dan perender NVIDIA yang kompatibel,
klip RED dapat mendekompresi dan melakukan debayer langsung di GPU melalui CUDA IPC
lalu mentransfernya ke Vulkan.

Untuk ketentuan lisensi SDK dan runtime vendor, lihat
[Lisensi](../../licenses.md#nonfree-sdk-and-codec-terms).
