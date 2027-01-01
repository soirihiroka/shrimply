# Windows

Windows derlemeleri topluluk tarafından desteklenmektedir.

## Gereksinimler

- **İşletim Sistemi:** Windows 10 veya üzeri (x86-64).
- **GPU:** Güncel NVIDIA sürücülerine sahip NVIDIA GPU (Turing'den Blackwell'e; GTX 900+ çalışabilir).
- **Paket yöneticisi:** [WinGet](https://aka.ms/getwinget) (Windows Uygulama Yükleyicisi ile birlikte gelir).

## WinGet ile kurulum

Shrimply WinGet kaynağını kaydetmek ve Shrimply Tumbleweed'i (`main` dalından sürekli güncellenen derlemeler) yüklemek için PowerShell'de kurulum betiğini çalıştırın:

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Tumbleweed'in yanına Shrimply Dev'i (`dev` dalından aktif geliştirme derlemeleri) yüklemek için (`shrimply-dev` komutunu ekler):

```powershell
irm https://shrimply.pages.dev/install-dev.ps1 | iex
```

İlk kurulumda aynı Windows hesabıyla yönetici istemini onaylayın, ardından `shrimply` (veya `shrimply-dev`) komutunu kullanmak için yeni bir terminal açın.

En son derlemelere güncellemek için:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### Taşınabilir arşiv

Alternatif olarak [GitHub Sürümleri](https://github.com/soirihiroka/shrimply/releases) sayfasından Windows `.zip` arşivini (Tumbleweed için `shrimply-windows-x86_64.zip` veya Dev için `shrimply-dev-windows-x86_64.zip`) indirin, ayıklayın ve Tumbleweed için `shrimply.exe` ya da Dev için `shrimply-dev.exe` dosyasını çalıştırın.
