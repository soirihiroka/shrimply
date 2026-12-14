# Windows

Windows şu anda topluluk tarafından desteklenmektedir.

## Gereksinimler

* **İşletim Sistemi**: Windows 10 veya üzeri (x86_64).
* **GPU**: güncel NVIDIA sürücülerine sahip uyumlu bir NVIDIA GPU (Turing'den Blackwell'e; GTX 900+ çalışabilir).

## Kurulum

### WinGet

Bunu [WinGet](https://aka.ms/getwinget) yüklü PowerShell'de çalıştırın.

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

İlk kullanımda, yönetici istemini aynı Windows hesabıyla onaylayın. [Kurulum betiği](https://shrimply.pages.dev/install.ps1), bu bilgisayarda güvenmeden ve Shrimply kaynağını kaydetmeden önce katalog sertifikasının SHA-256 değerini denetler. Ardından WinGet, hesabınız için Shrimply Dev'i yükler. `shrimply` komutunu çalıştırmak için yeni bir terminal açın.

Shrimply Dev'i güncellemek için şunu çalıştırın

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### Taşınabilir ZIP

[GitHub Sürümleri](https://github.com/soirihiroka/shrimply/releases) sayfasından Windows ZIP dosyasını indirin, çıkarın ve `shrimply.exe` dosyasını çalıştırın.
