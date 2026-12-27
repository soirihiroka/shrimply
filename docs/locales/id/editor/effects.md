# Pengubah

Pengubah (modifier) mengubah tampilan atau suara klip. Pilih klip lalu buka **Efek**
di inspektor untuk menambahkan pengubah dan menyesuaikan pengaturannya.

## Cara pengubah digabungkan

Setiap pengubah bekerja pada hasil pengubah di atasnya. Untuk membuat latar belakang
judul, gunakan **Koreksi warna** untuk menonjolkan nuansa hangat matahari terbenam,
**Potong (Crop)** untuk membingkai matahari, dan **Buram Gaussian** untuk melembutkan detail di belakang
teks.

![Matahari terbenam yang sama di setiap tahap, dari bidikan mentah ke warna yang lebih hangat, potongan persegi, dan buram lembut.](../img/editor-modifier-stages.svg)

Pengubah yang tersedia bergantung pada klip dan efek yang sudah diterapkan.
**Vektorisasi** mengubah gambar menjadi jalur untuk efek vektor dan
[transisi](transitions.md#visual-intros-and-outros). **Rasterisasi** mengubah
konten seperti bentuk atau adegan 3D menjadi piksel untuk efek seperti buram.

Untuk menggunakan kembali efek, pilih **Salin** pada kartunya, lalu **Tempel Pengubah** pada
klip target. **Ganti Properti** (<kbd>Ctrl+Shift+V</kbd> / <kbd>⌘⇧V</kbd>)
mengganti semua properti dan pengubah pada klip target.

## Kartu klip bawaan

Di atas tumpukan pengubah, klip visual menyediakan kartu tetap:

- Pemutaran mengontrol kecepatan (pecahan eksak; nilai negatif memutar mundur),
  pembatasan laju bingkai (Asli atau laju khusus yang diterapkan pada visual maupun
  keyframe), serta mode pengulangan (Ulangi, Ping Pong, Tahan, atau Kosong).
- Stabilisasi menawarkan stabilisasi kamera L1 dan MeshFlow (nonaktif saat
  aliran video masker alfa aktif).
- Kompositing mengontrol visibilitas, upsampling, opasitas, mode campuran, dan
  masker alfa tingkat kartu.
- Transformasi dan Buram gerak mengatur posisi, skala, rotasi, titik jangkar, serta
  sudut rana, fase, dan jumlah sampel.

Klip audio impor dimulai dengan pengubah Penguatan (Gain) pada 0 dB kecuali
[proyek yang diimpor](interchange.md) menentukan level lain. Anda dapat mengubah urutan, menonaktifkan,
atau menghapusnya seperti pengubah lainnya.

## Cache render

Alih-alih menu proxy terpisah, tambahkan pengubah Cache di titik tumpukan visual
atau audio yang ingin Anda pra-render:

- Pada klip visual raster, tambahkan Cache, pilih preset H.265 (Ringkas, Seimbang,
  Tinggi, atau Lossless), lalu klik **Panggang (Bake)** (atau **Panggang Ulang** setelah perubahan di atasnya).
- Pada klip audio, tambahkan Cache, pilih Opus (Ringkas, Seimbang, Tinggi) atau FLAC
  Lossless, lalu klik **Panggang** / **Panggang Ulang**.

## Tiga cara membuat masker

| Pendekatan | Cara menyiapkan | Penggunaan umum |
| --- | --- | --- |
| Masker header kartu | Klik ikon Masker pada header Kompositing (pada keluaran raster) atau kartu pengubah raster mana pun selain Cache. | Membatasi opasitas atau satu efek saja (seperti buram atau gradasi warna) ke Persegi Panjang, Elips, atau Poligon yang digambar di kanvas dengan kontrol pelembutan tepi, kelengkungan, dan balikkan. |
| Pengubah Masker klip ke klip | Tambahkan pengubah raster Masker, lalu seret tombol **Sumber** miliknya dari inspektor ke klip visual lain di linimasa. | Menggunakan teks beranimasi, bentuk, video, atau adegan Ebi di trek lain sebagai matte alfa atau luma langsung. |
| Segment Anything 2 | Tambahkan Segment Anything 2 (atau Isi Transparan), letakkan titik latar depan/belakang atau kotak di kanvas pratinjau, lalu klik **Analisis**. | Melacak dan memisahkan subjek bergerak di seluruh bingkai video melalui [Server Inferensi](../servers/compute-server.md). |

## Katalog pengubah

| Tahap atau trek | Pengubah |
| --- | --- |
| Adegan 3D (`.obj`) | Tanah, Cahaya Titik, Matahari, Objek 3D, Bentuk 3D, Teks 3D |
| Vektor | Transformasi, Opasitas, Ulangi, Jalur goyah, Ofset jalur (khusus Paint), HSV, Masker teks (khusus Teks) |
| Raster: transformasi & batas | Transformasi, Potong (persentase atau piksel), Pin Sudut, Batas tekstur, Sampling, Distorsi lensa |
| Raster: warna & nada | Koreksi warna, Gradasi warna, Mixer kanal, Duotone, Balikkan, Posterisasi, Ambang batas, Dithering |
| Raster: buram, pendar & tajamkan | Buram Gaussian, Buram terarah, Buram radial, Buram zoom, Tajamkan, Pendar, Vinyet |
| Raster: keying, matte & cache | Opasitas, Chroma key, Luma key, Masker, Segment Anything 2, Isi Transparan, Garis tepi alfa, Bayangan jatuh, Cache |
| Raster: gaya & lengkungan | Kuwahara, Mosaik, Halftone, CRT, Derau, Aberasi kromatik, Deteksi tepi, Emboss, Erosi, Fisheye, Pusaran, Tonjolan, Gelombang, Cermin, Kaleidoskop, Peta perpindahan |
| Audio | Cache, Penguatan, Pan, Nada (Pitch), Pengurang derau (RNNoise / DeepFilterNet), EQ 3-band, Filter, Noise gate, Lebar stereo, Tremolo, Bitcrusher, Chorus, Kompresor, Limiter, Reverb, Dekat, Mikrofon telepon, Gema, Distorsi, [Ubah Suara](integrations/local-ai.md#speech-and-voice) |

## Keyframe, kurva, dan ekspresi

Properti yang dapat dianimasikan di inspektor memiliki sakelar Keyframe dan Ekspresi:

- Grafik keyframe mengedit nilai skalar dalam mode RawValue, kecepatan spasial atau warna
  dalam mode Speed, dan pilihan diskret dalam mode Step, dengan 73 preset easing
  (Manim Smooth secara bawaan) serta salin dan tempel keyframe dengan <kbd>Ctrl+C</kbd> / <kbd>Ctrl+V</kbd>
  (<kbd>⌘C</kbd> / <kbd>⌘V</kbd>).
- Sakelar kode di samping properti mengevaluasi [ekspresi Ebi](../ebi/expressions.md)
  dari `value` properti saat ini (seperti `value + sin(t * 4) * 20`) dan
  dapat merutekan sinyal antar klip di bagian Sinyal.

## Klip dan alat Paint

Memilih klip Paint (dibuat dari **Tambah → Tambah klip… → Paint**) menambahkan alat gambar
vektor ke rel kiri panel Pratinjau:

| Alat | Pintasan | Tindakan |
| --- | --- | --- |
| Pena | <kbd>B</kbd> | Menggambar goresan vektor (<kbd>[</kbd> / <kbd>]</kbd> mengubah ukuran kuas; palet contoh memilih tekstur kuas). |
| Isi | <kbd>F</kbd> | Mengisi area tertutup. |
| Penghapus | <kbd>E</kbd> | Menghapus segmen goresan. |
| Sesuaikan titik | Tahan <kbd>Ctrl</kbd> | Membentuk ulang titik kontrol pada goresan yang ada. |
| Transformasi Goresan | <kbd>T</kbd> | Memindahkan, mengubah skala, atau memutar goresan terpilih. |
| Kulit bawang (Onion skin) | −1 / +1 | Menampilkan lapisan bingkai Paint yang berdekatan untuk animasi bingkai demi bingkai. |
