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

Kedua perintah mengembalikan `target` yang dapat Anda teruskan ke `--project` atau atur melalui `SHRIMPLY_PROJECT` (jalur `.shrimp` lokal atau `SERVER_URL#PROJECT_UUID`). Atur `SHRIMPLY_CLIP` ke UUID klip dari `clips list` agar tidak perlu mengulang target klip. Flag eksplisit menimpa nilai bawaan lingkungan.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

## Merender proyek

Render proyek `.shrimp` tanpa membuka editor (jika ada sesi aktif, perenderan menggunakan cuplikannya saat ini):

```console
$ shrimply render --project project.shrimp -o video.mp4
$ shrimply render --help
```

Impor [linimasa eksternal](interchange.md) dan simpan sebagai `.shrimp` di editor terlebih dahulu. Sumber Blender dan Manim harus sudah disetujui di **Pengaturan → Sumber Tepercaya**.

## Benchmark pemutaran

- `shrimply player performance --project project.shrimp` membaca waktu rata-rata bergulir/P95/P99 (dalam nanodetik) dari sesi editor yang terbuka.
- `shrimply player benchmark --project project.shrimp --frames 120` menjalankan lintasan dingin dan hangat tanpa antarmuka pada worker pratinjau native serta melaporkan throughput, latensi, dan profil per tahap.
