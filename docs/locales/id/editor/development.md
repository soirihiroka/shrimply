# Pengembangan Editor

Membangun Shrimply dari sumber memerlukan setidaknya **70 GB** ruang disk kosong
(**200 GB+ direkomendasikan**). Jalankan semua tugas build dan pemeriksaan Rust
melalui `Makefile` root.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` membangun dan meluncurkan Shrimply, mencatat log ke
`target/shrimply-dev.log`.

## Nix

Memerlukan Nix 2.27+ di Linux x86-64 dan menggunakan
[cache biner CUDA NixOS](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Jalankan `nix develop --accept-flake-config` untuk shell pengembangan
interaktif.

## Build web

Memerlukan target `wasm32-unknown-unknown`, Clang, Emscripten, Bun, `uv`, dan
versi CLI `wasm-bindgen` yang disematkan di `Cargo.lock`:

```console
$ git submodule update --init --recursive
$ make dev-nori-web
```

`make nori-web` membangun situs statis ke `target/nori-web/site` (layani melalui
HTTPS atau `localhost`; lihat [Web](web.md) untuk penyimpanan dan penggunaan
peramban), dan `make nori-web-check` memeriksa target peramban.

## Penimpaan alat, pemeriksaan, dan Docker

- **Slang:** Diunduh otomatis selama build; atur `SLANG_LIBRARY_DIR` dan
  `SLANG_INCLUDE_DIR` untuk menggunakan instalasi lokal.
- **Alat SPIR-V:** Atur `SPIRV_OPT` dan `SPIRV_VAL` jika berada di luar `PATH`.
- **FFmpeg:** `make linux-ffmpeg` membangun checkout yang disematkan di bawah
  `external/ffmpeg`.

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` melewati pemeriksaan Python dan dokumentasi di macOS.

## Otomasi jendela dan penimpaan tema

Luncurkan build debug dengan `SHRIMPLY_NORI_INSPECT=1` (berikan jalur proyek
untuk membuka jendela editor) dan kirim perintah JSON berpemisah baris baru pada
stdin (`wait_for`, `snapshot`, `click`, `move`, `drag`, `scroll`, `press`,
`type`, `screenshot`, `close`); respons tiba di stdout yang dicocokkan
berdasarkan `id`:

```json
{"id":0,"method":"wait_for","selector":"preview","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":3,"method":"screenshot","crop":"preview","path":"/tmp/nori-preview.png"}
{"id":4,"method":"screenshot","crop":[16,48,280,120],"path":"/tmp/nori-detail.png"}
{"id":5,"method":"click","target":"button.project-menu"}
{"id":6,"method":"close"}
```

Tunggu balasan `wait_for` sebelum mengeluarkan perintah yang bergantung pada kesiapan editor. Hilangkan `crop` untuk menangkap seluruh frame. Untuk menangkap sebagiannya, gunakan ID node dari `snapshot` (seperti `preview`, `inspector`, atau `timeline`) atau batas `[x, y, width, height]` dalam koordinat jendela logis. Ika menangkap piksel yang dikomposisikan, termasuk UI yang tumpang tindih. Nori memperhitungkan inset jendela dan skala layar, membulatkan ke luar ke piksel utuh, dan memotong ke frame. Balasan menyertakan piksel fisik `origin`, `width`, dan `height`. Pemotongan yang kosong atau sepenuhnya di luar layar akan mengembalikan kesalahan tanpa menulis file.

| Variabel lingkungan | Contoh | Efek |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Menimpa gaya jendela (`liquid-glass` di macOS, `material-expressive` di Android, `adwaita` di tempat lain). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Menimpa warna aksen tema (dan seed Material Expressive). |

## Lisensi

Shrimply dilisensikan di bawah GNU General Public License, versi 3 atau lebih
baru. Lihat [Lisensi](../licenses.md) untuk ketentuan GPU SDK nonfree, RAW
kamera, FDK AAC, dan bobot model.
