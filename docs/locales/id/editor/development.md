# Pengembangan Editor

Membangun Shrimply dari sumber memerlukan setidaknya **70 GB** ruang disk kosong (**200 GB+ direkomendasikan**). Semua perintah Rust dijalankan melalui `Makefile` root.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` membangun dan meluncurkan Shrimply serta mencatat log ke `target/shrimply-dev.log`.

## Nix

Memerlukan Nix 2.27+ (x86_64 Linux) dan menggunakan [cache biner CUDA NixOS](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Jalankan `nix develop --accept-flake-config` untuk shell pengembangan.

## Build web

Memerlukan target `wasm32-unknown-unknown`, Clang, Emscripten, Bun, `uv`, dan CLI `wasm-bindgen` yang sesuai dengan `Cargo.lock`:

```console
$ make dev-nori-web
```

`make nori-web` membangun situs statis ke `target/nori-web/site` (layani melalui HTTPS atau loopback di Chromium dengan WebGPU dan File System Access diaktifkan). `make nori-web-check` memeriksa target peramban.

## Penimpaan alat

- **Slang**: diunduh saat proses build; atur `SLANG_LIBRARY_DIR` dan `SLANG_INCLUDE_DIR` untuk menggunakan salinan lokal.
- **Alat SPIR-V**: atur `SPIRV_OPT` dan `SPIRV_VAL` jika berada di luar `PATH`.
- **FFmpeg**: `make linux-ffmpeg` membangun FFmpeg yang disematkan dari `external/ffmpeg`.

## Pemeriksaan dan Docker

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` melewati pemeriksaan Python dan dokumentasi di macOS.

## Otomasi jendela dan penimpaan tema

Jalankan build debug dengan `SHRIMPLY_NORI_INSPECT=1` (berikan jalur proyek untuk membuka jendela editor) dan kirimkan permintaan JSON berpemisah baris baru pada stdin (`wait_for`, `snapshot`, `click`, `move`, `drag`, `scroll`, `press`, `type`, `screenshot`, `close`); respons tiba di stdout yang dicocokkan berdasarkan `id`.

```json
{"id":0,"method":"wait_for","selector":"button.project-menu","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":4,"method":"close"}
```

Variabel lingkungan opsional menimpa tampilan yang tersimpan saat peluncuran:

| Variabel | Contoh | Efek |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Menimpa gaya jendela (`liquid-glass` di macOS, `material-expressive` di Android, `adwaita` di tempat lain). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Menimpa warna aksen tema (dan seed Material Expressive). |

## Lisensi

Shrimply dilisensikan di bawah GNU General Public License, versi 3 atau lebih baru. Untuk ketentuan GPU SDK nonfree, RAW kamera, dan FDK AAC, lihat [Lisensi](../licenses.md#nonfree-sdk-and-codec-terms); untuk penyiapan worker RAW kamera, lihat [Codec Nonfree](integrations/nonfree-codecs.md).
