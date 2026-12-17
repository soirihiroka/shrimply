# Windows

Build Windows didukung oleh komunitas.

## Persyaratan

- **OS:** Windows 10 atau yang lebih baru (x86-64).
- **GPU:** GPU NVIDIA (Turing hingga Blackwell; GTX 900+ mungkin berfungsi) dengan driver NVIDIA terbaru.
- **Pengelola paket:** [WinGet](https://aka.ms/getwinget) (disertakan bersama Windows App Installer).

## Pasang dengan WinGet

Jalankan skrip penyiapan di PowerShell untuk mendaftarkan sumber WinGet Shrimply
dan memasang Shrimply Dev:

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Setujui permintaan administrator pada pemasangan pertama dengan akun Windows yang
sama, lalu buka terminal baru untuk menggunakan `shrimply`.

Untuk memperbarui ke build terbaru:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
```

### Arsip portabel

Sebagai alternatif, unduh arsip `.zip` Windows dari
[GitHub Releases](https://github.com/soirihiroka/shrimply/releases), ekstrak,
lalu jalankan `shrimply.exe`.
