# Cara Kerja

`shrimply-project-server` meng-host proyek Shrimply bersama, riwayat revisi, media beralamat konten, dan sesi perekaman langsung melalui gRPC di atas HTTP/2 (protokol 6, port default `27486`).

- **`GET /v1`** melaporkan versi protokol, versi build, revisi Git, dan nama server untuk pemeriksaan kompatibilitas sebelum masuk.
- **Penemuan LAN** mengumumkan `_shrimply._tcp.local.` melalui DNS-SD pada alamat non-loopback kecuali jika `SHRIMPLY_PROJECT_SERVER_DISCOVERY=0`.
- **Penyimpanan** menyimpan metadata, revisi, dan berkas teks tertanam dalam satu basis data SQLite, serta media biner terdeduplikasi di `<database>.blobs/<sha256>` (unggahan terpotong yang dapat dilanjutkan, pembacaan rentang byte, puncak gelombang bersama). **Bersihkan cache** menghapus media lokal yang diunduh dan aset Ebi.

## Proyek bersama

Pilih [server proyek](install.md) Anda di bawah **Lokasi** saat membuat proyek, atau buka proyek bersama yang sudah ada dari peluncur. Kolaborator mempertahankan playhead dan pilihan masing-masing secara independen; suntingan yang tidak tumpang tindih digabungkan ke revisi terbaru, sementara suntingan aktif memerlukan koneksi server.

Gunakan **Simpan Sebagai** untuk mengekspor berkas `.shrimp` lokal beserta folder `.media` di sebelahnya (pindahkan keduanya bersama-sama). Render sumber Blender dan Manim ke media sebelum mengimpornya ke dalam proyek bersama. Server ini juga meneruskan aliran perekaman langsung bersama dan rekaman jarak jauh antar-host yang terhubung sesuai permintaan.

## Riwayat versi

Setiap suntingan yang dipublikasikan membuat satu revisi. Tingkatkan versi Shrimply dan server proyek secara bersamaan. Alamatkan proyek bersama di CLI dengan `SERVER_URL#PROJECT_UUID`:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Hapus `--dry-run` untuk memublikasikan revisi yang dipulihkan sebagai head baru (`--expected-head` menolak pemulihan jika ada suntingan lebih baru yang masuk).

## Berkas teks proyek

Proyek dapat menyematkan skrip dan data teks di bawah jalur yang peka huruf besar/kecil (hingga 512 berkas, masing-masing 256 KiB, total 2 MiB). Pemeriksaan digest mencegah penulisan yang usang menimpa suntingan bersamaan:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Skrip Ebi tertanam me-resolve impor relatif di dalam pohon berkas proyek; aset HTTP jarak jauh yang diambil oleh skrip Ebi bersama dipin di server untuk semua kolaborator.
