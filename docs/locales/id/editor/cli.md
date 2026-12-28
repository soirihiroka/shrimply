# CLI

Di desktop, pilih **Pasang** di bawah **Pengaturan → Integrasi → Baris Perintah** untuk menambahkan `shrimply` dan `ebi` ke `PATH` Anda (buka ulang terminal Anda setelahnya). Tautan `ebi` menjalankan [CLI Ebi](../ebi/cli.md) melalui executable yang sama.

## Menemukan perintah

```console
$ shrimply --help
$ shrimply cli search "trim a clip"
$ shrimply clips trim --help
$ shrimply schema clips trim
```

Gunakan `--project PATH` untuk memilih proyek dan `--dry-run` untuk pratinjau penyuntingan yang didukung.

## Proyek dan sesi aktif

```console
$ shrimply project list --server http://localhost:27486 --query "Demo"
$ shrimply project sessions list
```

Kedua perintah mengembalikan `target` yang dapat Anda teruskan ke `--project` atau atur melalui `SHRIMPLY_PROJECT` (jalur `.shrimplydb` lokal atau `SERVER_URL#PROJECT_UUID`). Atur `SHRIMPLY_CLIP` ke UUID klip dari `clips list` agar tidak perlu mengulang target klip. Flag eksplisit menggantikan default lingkungan.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

Untuk proyek desktop baru, pilih jalur basis data yang belum digunakan. Buka rekam jepret `.shrimp` yang ada untuk mengimpor salinan baru. Hilangkan `--destination` untuk menggunakan nama file yang belum digunakan di sebelah rekam jepret.

```console
$ shrimply --project demo.shrimplydb project create --name Demo
$ shrimply --project demo.shrimplydb project export --destination demo.shrimp
$ shrimply --project demo.shrimp project open --destination review.shrimplydb
$ shrimply --project review.shrimplydb project history list --grouped
$ shrimply --project review.shrimplydb project history checkout --revision 0
```

Gunakan `target` yang dikembalikan sebagai argumen `--project` berikutnya untuk mengedit checkout tersebut. Jalur basis data saja akan mengikuti cabang default. Proyek lokal dan bersama menggunakan [perintah riwayat](../servers/project-server.md#cli-version-history) yang sama.

## Merender proyek

Render proyek `.shrimplydb` tanpa membuka editor (jika ada sesi aktif, rendering menggunakan rekam jepretnya saat ini):

```console
$ shrimply render --project project.shrimplydb -o video.mp4
$ shrimply render --help
```

Impor [timeline eksternal](interchange.md) dan simpan sebagai `.shrimplydb` di editor terlebih dahulu. Sumber Blender dan Manim harus sudah disetujui di **Pengaturan → Sumber Tepercaya**.

## Benchmark pemutaran

- `shrimply player performance --project project.shrimplydb` membaca waktu rata-rata bergulir/P95/P99 (dalam nanodetik) dari sesi editor yang terbuka.
- `shrimply player benchmark --project project.shrimplydb --frames 120` mengukur worker pratinjau saja. Ini melaporkan throughput, latensi, dan profil per tahap. Tambahkan `--replays 1` untuk pemutaran pertama dan satu pengulangan pada frame rate proyek sebelum tahap throughput. Gunakan `--preview-extent '[1280,720]'` untuk mengatur batas pratinjau worker.
- `shrimply player benchmark --project project.shrimplydb --editor --frames 120 --replays 1` membuka jendela editor terpisah, memutar 120 frame pertama dua kali, lalu menutup jendela dan melaporkan hasilnya. Editor menggunakan ukuran pratinjau sebenarnya.

Kedua mode benchmark membaca proyek yang disimpan. Gunakan `--dry-run` untuk memvalidasi permintaan tanpa memulai pemutaran dan `--if-revision REVISION` untuk mensyaratkan revisi konten tertentu.

Biarkan jendela benchmark tetap terlihat dan jangan ubah transport maupun ukuran jendela. Mode editor memerlukan basis data lokal atau proyek bersama. Editor memutar dengan pengaturan audio, timeline, dan pratinjau biasanya. Satu kali jalan melaporkan batas pratinjau yang diminta dalam piksel dan dimensi tekstur setiap gambar yang ditampilkan. Rendering pratinjau tanpa batas memiliki extent null.

Setiap entri dalam `presentations` sesuai dengan satu frame proyek yang dijadwalkan. Ini mencatat waktu permintaan, penyelesaian worker, dan presentasi jendela relatif terhadap awal pemutaran. Presentasi berarti editor mengirimkan buffer jendela ke kompositor. Ini tidak mengukur scanout layar fisik.

- `latency_ns` mengukur dari batas frame yang dijadwalkan pada jam pemutaran hingga presentasi, dengan durasi permintaan sebenarnya sebagai batas bawah.
- `missed_frames` mencakup frame yang terlambat, dilewati, dan tidak ditampilkan. `max_consecutive_misses` memberikan rentetan terpanjang.
- `p95_ns` memeringkat seluruh lintasan. Presentasi yang hilang berada di peringkat setelah setiap latensi yang terukur. Jika hal itu menempatkan persentil ke-95 di antara frame yang hilang, hasilnya adalah null.
- `p95_delivery_interval_ns` mengukur jeda antar gambar yang ditampilkan secara berurutan. Baris waktu di `profile` hanya mencakup sampel terbaru.
