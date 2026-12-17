# Transisi

Intro dan outro menganimasikan awal atau akhir satu klip (termasuk di atas trek
di bawahnya atau transparansi). Transisi potongan menjembatani dua klip yang bersentuhan pada trek
yang sama.

![Seret sudut atas ke dalam untuk intro atau outro. Klik bagian atas potongan untuk menambahkan transisi antar klip.](../img/editor-transitions.svg)

## Pegangan dan gestur linimasa

Gerakkan penunjuk di sepanjang tepi atas klip. Tanda bidik muncul di
sudut-sudut dan di titik pertemuan dua klip.

1. Seret ke dalam dari sudut kiri atas untuk intro atau dari sudut kanan atas
   untuk outro. Seret pegangan untuk menyesuaikan durasi.
2. Untuk menambahkan transisi potongan, klik bagian atas potongan tempat dua klip bertemu.
   Hapus dulu intro atau outro pada potongan tersebut. Pada potongan kosong, seret ke kiri untuk
   outro atau ke kanan untuk intro.
3. Seret salah satu pegangan luar untuk mengubah ukuran transisi secara merata di kedua sisi
   potongan. Seret tepi atas di antara pegangan untuk memindahkan posisi potongan.
4. Klik area berbayang di bawah pegangan untuk memeriksa transisi.
   Buka **Sumber** di inspektor untuk memutar pratinjau A/B terisolasi (menampilkan kartu A
   dan B, pemutaran ulang goresan, morphing teks, atau meter audio A/B).
5. Untuk menghapus transisi, seret pegangannya kembali ke tepi klip atau potongan
   hingga durasinya mencapai nol. Jangan tekan <kbd>Delete</kbd>,
   <kbd>Backspace</kbd>, atau <kbd>D</kbd> saat transisi dipilih, karena
   pintasan hapus akan menghapus klip itu sendiri.

## Potongan gerak tertaut dan tidak tertaut

Enam transisi potongan visual (Geser Cepat, Zoom Mendadak, Putar, Dorong Pantul, Balik, dan
Glitch) adalah preset gerak yang menyediakan sakelar **Tertaut** di inspektor:

- Saat Tertaut aktif (bawaan), klip keluar dan klip masuk berbagi
  gerak serta kurva yang selaras.
- Nonaktifkan Tertaut untuk memberi klip keluar dan klip masuk preset gerak
  serta kurva yang berbeda (misalnya memutar klip keluar sambil
  memantulkan klip masuk).
- Saat Tertaut nonaktif, menu Keluar dan Masuk hanya mencantumkan enam
  preset gerak tersebut. Aktifkan kembali Tertaut untuk kembali ke transisi standar seperti
  Cross Fade atau Usap.

## Intro dan outro visual

Intro dan outro tersedia di semua klip visual kecuali item 3D (`OBJ` dan
Gaussian Splatting), subtitel, dan komentar. Setiap ujung klip menyimpan
pengaturannya masing-masing.

| Klip | Jenis yang tersedia | Catatan |
| --- | --- | --- |
| Semua klip visual | Pudar, Geser, Geser + Pudar, Cambuk, Jatuh, Naik, Pop, Zoom + Buram, TV Nyala / TV Mati, Balik, Glitch, Usap, Iris, Usap Jam, Zoom, Putar, Buram, Pikselasi, Larut, Lipat Segitiga, Origami, Usap Garis, Kisi | Pop dan Jatuh menambahkan efek pegas atau pantulan; Cambuk menambahkan buram terarah; Zoom + Buram memilih titik fokus; Kisi membuka dengan lingkaran, persegi, belah ketupat, atau segi enam (atur Kekuatan arah ke 0% untuk menganimasikan semua sel bersamaan). |
| Klip teks | Morph | Menganimasikan per huruf atau per kata. |
| Klip Paint | Menggambar | Memutar ulang goresan dengan opsi tumpang tindih goresan, pengaturan waktu panjang, dan kemunculan isian. |
| Klip vektor (Teks, Bentuk, Paint, SVG, Gambar tervektorisasi) | Tulis / Hapus Tulis, Buat, Rakit Faset, Menyatu, Arus Kontur, Refraksi Halus, Resolusi Morfologis, Isian Hidup, Difusi Balik / Difusi | Pilih urutan Berurutan atau Serentak di seluruh jalur. |

## Transisi potongan dan pudar audio

| Kategori | Jenis |
| --- | --- |
| Visual: standar | Cross Fade, Pudar Melalui Warna, Usap, Morph, Iris, Usap Jam, Larut, Geser, Dorong, Zoom |
| Visual: preset gerak | Geser Cepat (arah, buram gerak), Zoom Mendadak (kekuatan), Putar (rotasi), Dorong Pantul (arah), Balik (perspektif), Glitch (kekuatan) |
| Audio: intro dan outro | Pudar dengan kurva interpolasi yang dapat dipilih |
| Audio: transisi potongan | Daya Sama (Equal Power) atau Linear |
