# Kodek Tidak Bebas

Build desktop di Linux, macOS, dan Windows dapat mendekode rekaman RED R3D
(`.r3d`) dan Blackmagic RAW (`.braw`) lokal melalui proses pekerja terisolasi
tanpa menyertakan SDK vendor berpemilik ke dalam biner editor utama.

## Penyiapan menurut format

| Format | Ketersediaan | Penyiapan |
| --- | --- | --- |
| RED R3D (`.r3d`) | Flatpak Linux x86-64, aplikasi macOS Apple Silicon, build Windows x86-64 | Buka **Pengaturan → Integrasi → Kodek Tidak Bebas**, tinjau perjanjian lisensi vendor, unduh adaptor serta pustaka runtime, lalu aktifkan pendekodean untuk klip baru. |
| Blackmagic RAW (`.braw`) dan build kustom | Build dari kode sumber | Bangun pekerja dan adaptor vendor terhadap SDK vendor, lalu arahkan `SHRIMPLY_BRAW_WORKER` atau `SHRIMPLY_RED_WORKER` ke berkas eksekusi pekerja. Lihat [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) untuk versi SDK dan flag build. |

Untuk ketentuan lisensi SDK dan runtime vendor, lihat
[Lisensi](../../licenses.md#nonfree-sdk-and-codec-terms).
