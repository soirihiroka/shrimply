# macOS

## Persyaratan

- **OS:** macOS 15 atau yang lebih baru.
- **Perangkat Keras:** Apple Silicon atau Intel Mac dengan Metal dan VideoToolbox.

## Instal di Mac Intel

Unduh arsip `macos-x86_64.zip` untuk kanal Anda dari [Rilis](https://github.com/soirihiroka/shrimply/releases), ekstrak, lalu pindahkan aplikasi ke Applications. Build ini menggunakan penandatanganan ad-hoc. Unduhan opsional RED dan Blackmagic RAW hanya tersedia untuk Apple Silicon di macOS.

## Pasang dengan Homebrew (Apple Silicon)

Instal Shrimply Tumbleweed (build bergulir dari `main`):

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Untuk menginstal Shrimply Dev (build pengembangan aktif dari `dev`) berdampingan dengan Tumbleweed sebagai `Shrimply Dev.app`:

```console
$ brew install --cask soirihiroka/tap/shrimply-dev
```

Untuk memperbarui ke build terbaru:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
$ brew upgrade --cask soirihiroka/tap/shrimply-dev
```

## Catatan platform

- Kedua cask menghapus atribut karantina macOS secara otomatis saat instalasi dan pembaruan (Shrimply ditandatangani secara ad-hoc).
- Shrimply menggunakan gaya jendela Liquid Glass secara default di macOS; ubah gaya di **Pengaturan → Tampilan**.
