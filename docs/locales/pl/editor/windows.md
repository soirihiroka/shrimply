# Windows

Kompilacje dla systemu Windows są wspierane przez społeczność.

## Wymagania

- **System operacyjny:** Windows 10 lub nowszy (x86-64).
- **GPU:** karta graficzna NVIDIA (od architektury Turing do Blackwell; modele GTX 900+ mogą działać) z aktualnymi sterownikami NVIDIA.
- **Menedżer pakietów:** [WinGet](https://aka.ms/getwinget) (dołączony do Instalatora aplikacji systemu Windows).

## Instalacja za pomocą WinGet

Uruchom skrypt instalacyjny w PowerShell, aby zarejestrować źródło WinGet dla
Shrimply i zainstalować Shrimply Dev:

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Zatwierdź monit administratora przy pierwszej instalacji na tym samym koncie
systemu Windows, a następnie otwórz nowy terminal, aby używać `shrimply`.

Aby zaktualizować do najnowszej kompilacji:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
```

### Archiwum przenośne

Możesz też pobrać archiwum `.zip` dla systemu Windows z serwisu
[GitHub Releases](https://github.com/soirihiroka/shrimply/releases), rozpakować
je i uruchomić `shrimply.exe`.
