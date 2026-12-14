# Windows

Windows saat ini didukung oleh komunitas.

## Persyaratan

* **OS**: Windows 10 atau yang lebih baru (x86_64).
* **GPU**: GPU NVIDIA yang kompatibel (Turing hingga Blackwell; GTX 900+ mungkin
  berfungsi) dengan driver NVIDIA terbaru.

## Pemasangan

### WinGet

Jalankan perintah ini di PowerShell dengan [WinGet](https://aka.ms/getwinget) terpasang.

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Pada penggunaan pertama, setujui permintaan administrator dengan akun Windows yang sama.
[Skrip penyiapan](https://shrimply.pages.dev/install.ps1)
memeriksa SHA-256 sertifikat katalog sebelum memercayainya di komputer ini
dan mendaftarkan sumber Shrimply. WinGet kemudian memasang Shrimply Dev untuk
akun Anda. Buka terminal baru untuk menjalankan `shrimply`.

Untuk memperbarui Shrimply Dev, jalankan

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### ZIP Portabel

Unduh ZIP Windows dari [GitHub Releases](https://github.com/soirihiroka/shrimply/releases),
ekstrak berkasnya, lalu jalankan `shrimply.exe`.
