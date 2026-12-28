# Windows

Build Windows didukung oleh komunitas.

## Persyaratan

- **OS:** Windows 10 atau yang lebih baru (x86-64).
- **GPU:** GPU NVIDIA (Turing hingga Blackwell; GTX 900+ mungkin berfungsi) dengan driver NVIDIA terbaru.
- **Pengelola paket:** [WinGet](https://aka.ms/getwinget) (disertakan bersama Windows App Installer).

## Pasang dengan WinGet

Jalankan skrip penyiapan di PowerShell untuk mendaftarkan sumber WinGet Shrimply dan menginstal Shrimply Tumbleweed (build bergulir dari `main`):

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Untuk menginstal Shrimply Dev (build pengembangan aktif dari `dev`) berdampingan dengan Tumbleweed (menyediakan `shrimply-dev`):

```powershell
irm https://shrimply.pages.dev/install-dev.ps1 | iex
```

Setujui permintaan administrator pada instalasi pertama dengan akun Windows yang sama, lalu buka terminal baru untuk menggunakan `shrimply` (atau `shrimply-dev`).

Untuk memperbarui ke build terbaru:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### Arsip portabel

Sebagai alternatif, unduh arsip `.zip` Windows (`shrimply-windows-x86_64.zip` untuk Tumbleweed atau `shrimply-dev-windows-x86_64.zip` untuk Dev) dari [GitHub Releases](https://github.com/soirihiroka/shrimply/releases), ekstrak arsip tersebut, lalu jalankan `shrimply.exe` untuk Tumbleweed atau `shrimply-dev.exe` untuk Dev.
