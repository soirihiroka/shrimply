# Ruang kerja

Buat proyek, atur dimensi kanvas dan frame rate-nya, lalu bekerja di empat
panel: Inspektor di kiri, Pratinjau di tengah, Scopes di kanan, dan Linimasa di
bagian bawah.

![Ruang kerja Shrimply dengan menu Linimasa di sebelah kiri penggaris waktu dan Monitor Audio di sebelah kanan](../img/editor-workspace-scopes.svg)

## Kontrol bilah atas

- Tampilkan atau sembunyikan Inspektor kiri (<kbd>Ctrl+1</kbd> / <kbd>⌘1</kbd>),
  Linimasa bawah (<kbd>Ctrl+2</kbd> / <kbd>⌘2</kbd>), dan panel Scopes kanan
  dari tiga tombol panel di bilah atas.
- Klik nama proyek untuk mengganti namanya, ikon penggeser untuk Pengaturan
  Proyek (Pengaturan, Info, dan Riwayat), **Ekspor** (<kbd>Ctrl+E</kbd> /
  <kbd>⌘E</kbd>) untuk merender, atau ikon menu untuk **Pengaturan** aplikasi
  (<kbd>Ctrl+,</kbd> / <kbd>⌘,</kbd>) dan **Pintasan** (<kbd>Ctrl+?</kbd> /
  <kbd>⌘?</kbd>).

## Inspektor, Baki Media, dan Sumber

Panel kiri mengubah tab-nya agar sesuai dengan pilihan Anda saat ini:

| Pilihan | Tab yang ditampilkan | Tujuan |
| --- | --- | --- |
| Tidak ada yang dipilih | Baki Media | Cari berkas proyek, klik **+** (Impor Berkas… atau Berkas Ebi Baru), seret aset ke trek, dan kelola sinkronisasi [Server Proyek](../servers/project-server.md). |
| Klip video atau audio | Efek, Sumber | Sesuaikan pemutaran, transformasi, dan [pengubah](effects.md) di Efek, atau telusuri media sumber yang belum dipangkas dengan jamnya sendiri di Sumber tanpa memindahkan playhead linimasa. Klik Info (ⓘ) untuk detail aliran. |
| [Klip Ebi](media.md#ebi-clips) | Efek, Sumber (Sumber / Pratinjau) | Efek menampilkan input [`reflect(...)`](../ebi/variables.md#reflected-inputs) dan koneksi Signals; Sumber beralih antara editor kode Ebi bawaan dan pratinjau adegan terisolasi. |
| [Klip subtitel](media.md#captions) | Teks, Efek, Sumber | Edit teks dan arah penulisan di Teks, atau aktifkan penimpaan Tata Letak dan Tampilan di Efek. |
| [Transisi](transitions.md) | Efek, Sumber | Pilih jenis transisi dan kurva di Efek, atau putar demonstrasi A/B di Sumber. |
| Trek atau Komentar | Trek / Inspeksi, atau Komentar | Aktifkan atau nonaktifkan trek, atur bahasa trek subtitel, atau edit catatan linimasa. |

## Rel alat pratinjau

Di sepanjang tepi kiri kanvas Pratinjau:

- Klik angka FPS langsung untuk membuka inspektor Kinerja (waktu frame, Hapus,
  dan Salin JSON).
- Aktifkan atau nonaktifkan panduan area aman dan perataan (gulir untuk
  memperbesar kanvas, seret klik tengah untuk menggeser, klik tengah untuk
  menyesuaikan tampilan).
- Saat [Server Inferensi](../servers/compute-server.md) menyediakan OCR, jeda
  pemutaran dan klik Pemilihan Teks untuk menyorot dan menyalin teks langsung
  dari frame video yang dirender.
- Memilih [klip lukis](effects.md#paint-clips-and-tools) menambahkan alat
  gambar vektor dan *onion-skin* ke rel yang sama.

## Scopes dan Monitor Audio

Scopes adalah panel analisis di sisi kanan, terpisah dari Inspektor. Memfokuskan
klip otomatis mengalihkan Scopes ke tampilan bawaan untuk jenis klip tersebut,
dan menu atas memungkinkan Anda memilih mode lain kapan saja:

| Klip yang difokuskan | Mode bawaan | Mode yang tersedia di menu tarik-turun |
| --- | --- | --- |
| Klip video atau tanpa pilihan | Waveform | Waveform dan RGB Parade (scope warna GPU langsung dari frame yang dikomposisikan). |
| Klip audio | Spektrogram | Spektrogram, Spektrum Frekuensi, Stereo Waveform (Kiri dan Kanan), Waveform, dan RGB Parade. |
| Klip Ebi | Pohon Elemen Ebi | Pohon elemen langsung di atas dan properti gaya/tata letak terhitung di bawah, dengan tombol pemilih elemen kanvas (ditambah Waveform dan RGB Parade). |

### Pengukur level audio langsung

Klik kanan pada header di sebelah kiri penggaris waktu untuk membuka menu
Linimasa. Aktifkan **Tampilkan monitor audio** untuk melihat level puncak stereo
dalam dB di tepi kanan linimasa.
