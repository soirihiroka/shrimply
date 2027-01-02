# Pengubah

Pengubah (modifier) mengubah tampilan atau suara klip. Pilih klip lalu buka **Efek**
di inspektor untuk menambahkan pengubah dan menyesuaikan pengaturannya.

## Cara pengubah digabungkan

Setiap pengubah bekerja pada hasil pengubah di atasnya. Untuk membuat latar belakang
judul, gunakan **Koreksi warna** untuk menonjolkan nuansa hangat matahari terbenam,
**Pangkas** untuk membingkai matahari, dan **Buram Gaussian** untuk melembutkan detail di belakang
teks.

![Matahari terbenam yang sama di setiap tahap, dari bidikan mentah ke warna yang lebih hangat, potongan persegi, dan buram lembut.](../img/editor-modifier-stages.svg)

Pengubah yang tersedia bergantung pada klip dan efek yang sudah diterapkan. **Vektorisasi** mengubah gambar menjadi jalur untuk efek vektor dan [transisi](transitions.md#visual-intros-and-outros). Anda dapat menambahkan **Buram Gaussian**, **Balikkan**, dan efek piksel lainnya langsung ke teks dan bentuk. Sumbernya tetap dapat diedit. Tempatkan efek jalur seperti **Shaky Path** sebelum efek piksel pertama. Memindahkan **Transformasi** sebelum atau sesudah blur akan mengubah apakah Anda menskalakan gambar bersih atau hasil yang sudah diburamkan.

Gunakan **Rasterisasi** saat Anda ingin memilih kisi sampel. Ini juga berfungsi pada gambar dan video. Atur kedua nilai **Ukuran** secara terpisah. Misalnya, pada kanvas 1920 × 1080, kisi 320 × 270 dengan upsampling **Terdekat** memberikan setiap sampel persegi panjang 6 × 4. Gunakan **Pikselasi** untuk kontrol ukuran blok langsung.

**Rasio aspek piksel** menunjukkan lebar satu sampel dibagi tingginya pada titik ini dalam tumpukan. Mengubahnya akan mengedit skala horizontal dari **Transformasi** berikutnya, dan menambahkan Transform terpusat jika diperlukan. Mengedit skala tersebut atau kisi sampel akan memperbarui rasio. Tidak ada nilai peregangan terpisah yang disimpan. Untuk transform yang dicondongkan, diberi mask, atau digerakkan ekspresi, edit transform secara langsung.

Untuk menggunakan kembali efek, pilih **Salin** pada kartunya, lalu **Tempel Pengubah** pada klip target. **Ganti Properti** (<kbd>Ctrl+Shift+V</kbd> / <kbd>⌘⇧V</kbd>) mengganti semua properti dan pengubah pada klip target.

**Animasikan boneka Inochi2D dari video**

1. Jalankan server komputasi. Penangkapan wajah menggunakan PyTorch pada perangkat yang dipilih dan memprioritaskan GPU CUDA jika tersedia. Untuk server pengembangan lokal, jalankan `make dev-compute-server`. Penyiapan pertama akan mengunduh dan memverifikasi bobot model. Image server sudah menyertakannya untuk penggunaan offline.
2. Di editor desktop, pilih video dan tambahkan **Inochi2D** sebagai pengubah aktif pertamanya. Pilih **Server penangkapan** sebelum memilih model. Defaultnya berjalan di localhost. Server jarak jauh menerima frame JPEG video yang diubah ukurannya, termasuk latar belakang. Hanya gunakan server yang Anda percaya.
3. Pilih file `.inp` atau `.inx` di bawah **Model**. Boneka akan menggantikan gambar video. Nonaktifkan pengubah untuk melihat gambar aslinya kembali.

Wajah terkuat di setiap frame menggerakkan parameter kepala, mata, alis, dan mulut yang sesuai. Nama konvensional seperti `Head:: Yaw-Pitch`, `Eye:: Left:: Blink`, dan `Mouth:: Shape` bekerja secara otomatis. Gunakan **Kekuatan ekspresi** untuk menyesuaikan gerakan dan beri keyframe pada **Fisika** untuk melepaskan atau memulai ulang gerakan sekunder.

Boneka memiliki transformasinya sendiri. Posisi adalah offset dari pusat kanvas. Penskalaan menggambar ulang mesh pada resolusi output. Detail halus tetap bergantung pada tekstur model.

Pratinjau dapat menampilkan pose diam atau frame terpecahkan terbaru saat penangkapan dan simulasi berjalan. Editor menyimpan cache gerakan wajah secara lokal untuk digunakan kembali pada boneka lain. Mengubah pembingkaian boneka membiarkan penangkapan dan simulasi tetap utuh. Ekspor menunggu pose yang diminta. Jika penangkapan pertama gagal, periksa server dan model, lalu nonaktifkan dan aktifkan kembali pengubah untuk mencoba lagi.

Dengan [CLI](cli.md), teruskan model saat menambahkan pengubah. Ganti proyek, ID klip, dan jalur file dengan milik Anda sendiri. Hapus `--dry-run` untuk menerapkannya.

```sh
shrimply --project shot.shrimplydb clips add-modifier --item-id "$CLIP_ID" --modifier Inochi2D --index 0 --model /path/to/avatar.inx --dry-run
```

Untuk kontrol langsung atas parameter rig individual dan penggerak fisika, lihat [Inochi2D di Ebi](../ebi/elements/media.md).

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

### Peredaman audio otomatis

Pilih klip audio dan atur **Peran** di **Pemutaran** atau di **Output** untuk generator dan keyboard. Gunakan **Utama** untuk narasi dan **Latar Belakang** untuk musik. Saat pemutaran dan ekspor, volume latar turun 12 dB ketika audio utama terdengar. Volume tetap rendah selama jeda singkat dan kembali perlahan saat jeda lebih panjang.

Musik dengan nama artis dan gambar sampul atau dengan nama artis, album, dan nomor trek diimpor sebagai latar belakang. Rekaman, berkas bertanda ucapan, dan berkas dengan informasi terbatas menjadi audio utama. Peran dapat diubah kapan saja.

## Cache render

Alih-alih menu proxy terpisah, tambahkan pengubah Cache di titik tumpukan visual
atau audio yang ingin Anda pra-render:

- Pada klip visual raster, tambahkan Cache, pilih preset H.265 (Ringkas, Seimbang,
  Tinggi, atau Lossless), lalu klik **Prarender** (atau **Render ulang** setelah perubahan di atasnya).
- Pada klip audio, tambahkan Cache, pilih Opus (Ringkas, Seimbang, Tinggi) atau FLAC
  Lossless, lalu klik **Prarender** / **Render ulang**.

## Tiga cara membuat masker

| Pendekatan | Cara menyiapkan | Penggunaan umum |
| --- | --- | --- |
| Masker header kartu | Klik ikon Masker pada header Kompositing (pada keluaran raster) atau kartu pengubah raster mana pun selain Cache. | Membatasi opasitas atau satu efek saja (seperti buram atau gradasi warna) ke Persegi Panjang, Elips, atau Poligon yang digambar di kanvas dengan kontrol pelembutan tepi, kelengkungan, dan balikkan. |
| Pengubah Masker klip ke klip | Tambahkan pengubah raster Masker, lalu seret tombol **Sumber** miliknya dari inspektor ke klip visual lain di linimasa. | Menggunakan teks beranimasi, bentuk, video, atau adegan Ebi di trek lain sebagai matte alfa atau luma langsung. |
| Segment Anything 2 | Tambahkan Segment Anything 2 (atau Isi Transparan), letakkan titik latar depan/belakang atau kotak di kanvas pratinjau, lalu klik **Analisis**. | Melacak dan memisahkan subjek bergerak di seluruh bingkai video melalui [Server Inferensi](../servers/compute-server.md). |

## Katalog pengubah

| Tahap atau track | Pengubah |
| --- | --- |
| Adegan 3D (`.obj`) | Ground, Point Light, Sun, 3D Object, 3D Shape, 3D Text |
| Vektor | Transform, Opacity, Repeat, Shaky path, Path offset (hanya Paint), HSV, Text mask (hanya Text) |
| Raster: transform & batas | Transform, Crop (persentase atau piksel), Corner Pin, Texture bounds, Sampling, Lens distortion, Camera shake |
| Raster: warna & nada | Color correction, Color grading, Color curves, Color space transform, LUT, Channel mixer, Duotone, Invert, Posterize, Threshold, Dithering |
| Raster: blur, cahaya & pertajam | Gaussian blur, Directional blur, Radial blur, Zoom blur, Bokeh blur, Tilt-shift, Sharpen, Glow, Vignette |
| Raster: pencahayaan | Lens flare, Anamorphic streaks, Starburst, Halation, Light rays, Light leaks, Light sweep |
| Raster: waktu & pengurangan noise | Echo, Time displacement, Video denoise |
| Raster: keying, matte & cache | Opacity, Chroma key, Luma key, Mask, Segment Anything 2, Transparent Fill, Alpha outline, Drop shadow, Cache |
| Raster: gaya & lengkungan | Kuwahara, Mosaic, Dots, Halftone, CRT, Noise, Chromatic aberration, Edge detection, Emboss, Erode, Fisheye, Twirl, Bulge, Wave, Mirror, Kaleidoscope, Displacement map, Turbulent displacement, Glitch |
| Audio | Cache, Gain, Pan, Pitch, Denoise (RNNoise / DeepFilterNet), 3-band EQ, Filter, Noise gate, Stereo width, Tremolo, Bitcrusher, Chorus, Compressor, Limiter, Reverb, Close up, Phone mic, Echo, Distortion, [Voice Change](integrations/local-ai.md#speech-and-voice) |

Untuk zoom cepat dengan tepi berwarna, tambahkan **Buram zoom** dan naikkan **Pemisahan warna**. Pindahkan **Tengah** ke titik yang harus tetap tajam. Untuk menambahkan pantulan dari sumber cahaya, posisikan **Suar lensa** di atasnya. **Garis cahaya anamorfik** dan **Pancaran bintang** menangkap area terang dalam klip. Naikkan **Ambang batas** untuk mengisolasi sorotan paling terang.

Di **Kurva warna**, pilih saluran dan seret titik secara vertikal. RGB dan saluran warna individual memiliki lima tingkat input tetap. Tiga kurva rona memiliki enam titik di sekitar roda warna. Setiap saluran menyimpan perubahannya saat Anda beralih ke saluran lain. Animasikan titik individual atau gunakan **Mix** untuk memudarkan seluruh koreksi.

Untuk menggerakkan **Displacement map** dengan klip lain, seret **Source** ke klip tersebut di timeline. Merah mengontrol pergeseran horizontal dan hijau mengontrol pergeseran vertikal. Area abu-abu tengah dan transparan membiarkan gambar tetap di tempatnya. **Fase** memutar arah pergeseran. Kosongkan sumber untuk kembali ke peta prosedural.

Tiga pengubah menggunakan frame sebelumnya dari klip yang sama, termasuk efek di atasnya dalam tumpukan. Di awal klip, pengubah ini hanya menggunakan frame yang tersedia.

- **Gema** memadukan salinan klip sebelumnya. Atur **Jarak bingkai** untuk jarak antar salinan dan **Decay** untuk seberapa cepat jejaknya memudar.
- **Pergeseran waktu** menyapu frame sebelumnya di seluruh gambar. **Angle** mengontrol arah dan **Frames** membatasi jeda.
- **Pengurangan derau video** menyelaraskan hingga empat frame sebelumnya dan menghaluskan piksel terdekat dalam setiap frame. Turunkan **Ambang batas** untuk mempertahankan lebih banyak detail. Atur **Kekuatan temporal** ke nol untuk pemfilteran spasial saja. Renderer desktop menggunakan optical flow. Browser mencari gerakan dalam satu piksel.

Setiap frame tambahan membutuhkan memori. Jika tumpukan melebihi anggaran renderer, turunkan **Frames** atau **Copies**, atau lakukan prarender untuk efek sebelumnya dengan **Cache**.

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

Memilih klip Paint (dibuat dari **Tambah → Tambah klip… → Lukis**) menambahkan alat gambar
vektor ke rel kiri panel Pratinjau:

| Alat | Pintasan | Tindakan |
| --- | --- | --- |
| Pena | <kbd>B</kbd> | Menggambar goresan vektor (<kbd>[</kbd> / <kbd>]</kbd> mengubah ukuran kuas; palet contoh memilih tekstur kuas). |
| Isi | <kbd>F</kbd> | Mengisi area tertutup. |
| Penghapus | <kbd>E</kbd> | Menghapus segmen goresan. |
| Sesuaikan titik | Tahan <kbd>Ctrl</kbd> | Membentuk ulang titik kontrol pada goresan yang ada. |
| Transformasi Goresan | <kbd>T</kbd> | Memindahkan, mengubah skala, atau memutar goresan terpilih. |
| Kulit bawang (Onion skin) | −1 / +1 | Menampilkan lapisan bingkai Paint yang berdekatan untuk animasi bingkai demi bingkai. |
