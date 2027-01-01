# Android

## Persyaratan

- **OS:** Android 13 atau lebih baru.
- **Perangkat keras:** Perangkat ARM 64-bit (`arm64-v8a`) dengan Vulkan 1.1 dan tingkat fitur perangkat keras Vulkan Android 1.
- **Pengelola paket:** [Obtainium](https://obtainium.imranr.dev) (melacak GitHub Releases untuk pembaruan otomatis).

## Pasang dengan Obtainium

1. Instal [Obtainium](https://obtainium.imranr.dev) di perangkat Anda.
2. Buka [Tambahkan Shrimply Tumbleweed ke Obtainium](https://apps.obtainium.imranr.dev/redirect?r=obtainium://app/%7B%22id%22%3A%22dev.shrimply.app%22%2C%22url%22%3A%22https%3A%2F%2Fgithub.com%2Fsoirihiroka%2Fshrimply%22%2C%22author%22%3A%22soirihiroka%22%2C%22name%22%3A%22Shrimply%22%2C%22additionalSettings%22%3A%22%7B%5C%22includePrereleases%5C%22%3Afalse%2C%5C%22fallbackToOlderReleases%5C%22%3Atrue%2C%5C%22includeZips%5C%22%3Atrue%2C%5C%22apkFilterRegEx%5C%22%3A%5C%22shrimply-android-arm64%5C%22%2C%5C%22versionDetection%5C%22%3Afalse%2C%5C%22sortMethodChoice%5C%22%3A%5C%22date%5C%22%7D%22%7D) dan ketuk **Tambah** untuk menginstal build bergulir dari `main`.
3. Secara opsional, buka [Tambahkan Shrimply Dev ke Obtainium](https://apps.obtainium.imranr.dev/redirect?r=obtainium://app/%7B%22id%22%3A%22dev.shrimply.app.dev%22%2C%22url%22%3A%22https%3A%2F%2Fgithub.com%2Fsoirihiroka%2Fshrimply%22%2C%22author%22%3A%22soirihiroka%22%2C%22name%22%3A%22Shrimply%20Dev%22%2C%22additionalSettings%22%3A%22%7B%5C%22includePrereleases%5C%22%3Atrue%2C%5C%22fallbackToOlderReleases%5C%22%3Atrue%2C%5C%22includeZips%5C%22%3Atrue%2C%5C%22apkFilterRegEx%5C%22%3A%5C%22shrimply-dev-android-arm64%5C%22%2C%5C%22versionDetection%5C%22%3Afalse%2C%5C%22sortMethodChoice%5C%22%3A%5C%22date%5C%22%7D%22%7D) untuk menginstal build pengembangan aktif dari `dev` secara berdampingan (`dev.shrimply.app.dev`).

### APK manual

Sebagai alternatif, unduh `shrimply-android-arm64.zip` (Tumbleweed) atau `shrimply-dev-android-arm64.zip` (Dev) dari [GitHub Releases](https://github.com/soirihiroka/shrimply/releases), ekstrak file `.apk` di dalamnya, lalu instal secara langsung.

## Berkas dan penyimpanan

Buka media melalui pemilih dokumen sistem untuk mengimpor salinan. Proyek yang
tersimpan dan hasil render yang diekspor muncul di aplikasi **Files** Android.
