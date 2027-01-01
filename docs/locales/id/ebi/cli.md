# CLI

[Pemasang CLI desktop](../editor/cli.md) menambahkan `ebi` dan
`shrimply`. Jalankan alat Ebi secara langsung dengan `ebi` atau melalui `shrimply ebi`.
Biner mandiri `ebi` juga mendukung alat-alat ini.

```console
$ shrimply ebi check scene.ebi
$ shrimply ebi watch scene.ebi --output preview.png
$ shrimply ebi render scene.ebi --time 500ms --output frame.png
$ shrimply ebi render deck.ebi --page 2 --output slide-02.png
$ shrimply ebi pages deck.ebi --output slides/
$ shrimply ebi video scene.ebi --output animation.mp4
```

## Skrip dan sesi interaktif

`ebi run FILE` mencetak nilai dari ekspresi akhir atau `return`
eksplisit. Entri tanpa hasil mencetak `()`. Gunakan `ebi run -` untuk input
standar, atau `--json` untuk hasil terstruktur.

```console
$ printf 'let price = 12\nprice * 3\n' | ebi run -
36
$ ebi repl
```

Pada prompt Ebi, masukkan ekspresi atau definisikan fungsi.

```ebi-repl
> let price = 12
> fn triple(value: Number): Number {
...     return value * 3
... }
> triple(price)
36
```

Di dalam REPL, tekan Tab untuk melengkapi nama, anggota, dan argumen bernama Ebi.
Gunakan tombol panah untuk menyunting baris atau memanggil kembali riwayat sesi. Blok dan
pemanggilan yang terbuka berlanjut pada prompt `...`. Ctrl-C menghapus input saat ini, `.reset`
menghapus definisi sesi, dan Ctrl-D atau `.exit` menutup sesi.
Impor dan aset diselesaikan dari direktori saat ini untuk stdin dan REPL,
serta dari direktori skrip untuk `ebi run FILE`. Kedua subperintah juga berfungsi
di bawah `shrimply ebi`.

## Subperintah

* `lint`: mengurai dan memeriksa tipe berkas entri beserta impornya, melaporkan
  peringatan performa statis tanpa memuat aset data atau membangun bingkai.
* `check`: mengevaluasi nilai sepenuhnya, memvalidasi kontrak visual, dan memaksa
  pemeriksaan geometri bawaan.
* `fmt FILE`: mencetak sumber terformat kanonis tanpa mengevaluasinya. Gunakan
  `--check` untuk keluar dengan kode 1 jika perubahan diperlukan, `--write` untuk memperbarui di tempat
  secara atomik, atau `-` untuk stdin. Flag tata letak: `--indent-width 2`,
  `--line-width 80`, `--tabs`. Gabungkan `lint`/`check --check-format`
  dengan `--deny-warnings` untuk memberlakukan pemformatan (kode `F101`).
* `duration`: menghitung durasi linimasa yang tepat tanpa merender. Melaporkan
  `forever` (beserta awalan terbatasnya) untuk animasi tak terbatas yang eksplisit.
* `inspect`: mengekspor dependensi sumber, input yang direfleksikan, tipe dan simbol
  yang diselesaikan, tata letak temporal, bukti verifikasi, dan diagnostik sebagai JSON.
* `render` / `pages` / `video` / `watch`: render satu frame (`--time`, `--frame`, atau `--page` berbasis 1), render setiap halaman presentasi ke direktori output (`pages --output DIR`), ekspor video MP4 H.264, atau pantau perubahan sistem file dan render ulang secara otomatis. Ekspor video memerlukan `--duration` terbatas untuk adegan tak terbatas.
* `profile`: mengukur tahap persiapan dan pemrosesan bingkai dingin/hangat tanpa
  melakukan rasterisasi atau pengodean PNG.

Instalasi desktop mengirimkan bingkai GPU ke enkoder H.264 platform
dengan `ebi video` maupun `shrimply ebi video`. Berkas eksekusi mandiri yang dibangun
terpisah menerima `--ffmpeg PATH` dan mengalirkan RGBA ke
berkas eksekusi FFmpeg yang dipilih.

## Penimpaan input yang direfleksikan

Teruskan nilai JSON bertipe ke input `reflect(...)` dengan `--set`. Simpan contoh ini sebagai `scene.ebi`.

```ebi
let seconds = reflect(2)
wait(seconds * 1s)
```

```console
$ shrimply ebi check scene.ebi --set scene.ebi::seconds=4
```

## Default, flag, dan kode keluar

* Default: `1920×1080`, `30` FPS, dan `96` DPI (timpa dengan
  `--width`, `--height`, `--fps`, `--dpi`).
* `--progress` mengeluarkan progres JSON lokal fase ke stderr tanpa mengubah
  stdout.
* `--warn-operations N` dan `--warn-prepare-ms N` menyesuaikan ambang batas peringatan
  (bukan batas eksekusi).
* Status keluar: `0` untuk berhasil, `1` untuk kesalahan validasi/evaluasi atau
  peringatan yang ditolak oleh `--deny-warnings`, `2` untuk argumen yang tidak valid.
