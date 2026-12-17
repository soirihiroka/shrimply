# Windows

Windows derlemeleri topluluk tarafından desteklenmektedir.

## Gereksinimler

- **İşletim Sistemi:** Windows 10 veya üzeri (x86-64).
- **GPU:** Güncel NVIDIA sürücülerine sahip NVIDIA GPU (Turing'den Blackwell'e; GTX 900+ çalışabilir).
- **Paket yöneticisi:** [WinGet](https://aka.ms/getwinget) (Windows Uygulama Yükleyicisi ile birlikte gelir).

## WinGet ile kurulum

Shrimply WinGet kaynağını kaydetmek ve Shrimply Dev'i kurmak için kurulum
betiğini PowerShell'de çalıştırın:

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

İlk kurulumda yönetici istemini aynı Windows hesabıyla onaylayın, ardından
`shrimply` komutunu kullanmak için yeni bir terminal açın.

En son derlemeye güncellemek için:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
```

### Taşınabilir arşiv

Alternatif olarak, [GitHub Releases](https://github.com/soirihiroka/shrimply/releases)
sayfasından Windows `.zip` arşivini indirin, çıkarın ve `shrimply.exe` dosyasını
çalıştırın.
