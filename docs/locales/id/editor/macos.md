# macOS

## Persyaratan

- **OS:** macOS 15 atau yang lebih baru.
- **Perangkat keras:** Mac Apple Silicon atau Intel.

## Instal di Mac Intel

Unduh arsip `macos-x86_64.zip` dari [Rilis](https://github.com/soirihiroka/shrimply/releases), ekstrak, lalu pindahkan aplikasi ke folder Applications.

## Pasang dengan Homebrew (Apple Silicon)

Pasang cask Shrimply:

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Untuk memperbarui ke build terbaru:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
```

## Catatan platform

- Cask secara otomatis menghapus atribut karantina macOS saat pemasangan dan
  pembaruan (Shrimply ditandatangani secara ad-hoc).
- Shrimply secara bawaan menggunakan gaya jendela Liquid Glass di macOS; ubah
  gaya di **Pengaturan → Tampilan**.
