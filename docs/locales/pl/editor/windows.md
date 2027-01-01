# Windows

Kompilacje dla systemu Windows są wspierane przez społeczność.

## Wymagania

- **System operacyjny:** Windows 10 lub nowszy (x86-64).
- **GPU:** karta graficzna NVIDIA (od architektury Turing do Blackwell; modele GTX 900+ mogą działać) z aktualnymi sterownikami NVIDIA.
- **Menedżer pakietów:** [WinGet](https://aka.ms/getwinget) (dołączony do Instalatora aplikacji systemu Windows).

## Instalacja za pomocą WinGet

Uruchom skrypt instalacyjny w programie PowerShell, aby zarejestrować źródło Shrimply WinGet i zainstalować Shrimply Tumbleweed (kompilacje ciągłe z gałęzi `main`):

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Aby zainstalować Shrimply Dev (aktywne kompilacje rozwojowe z gałęzi `dev`) obok Tumbleweed (udostępnia polecenie `shrimply-dev`):

```powershell
irm https://shrimply.pages.dev/install-dev.ps1 | iex
```

Zatwierdź monit administratora przy pierwszej instalacji na tym samym koncie Windows, a następnie otwórz nowy terminal, aby używać `shrimply` (lub `shrimply-dev`).

Aby zaktualizować do najnowszych kompilacji:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### Archiwum przenośne

Alternatywnie pobierz archiwum `.zip` dla systemu Windows (`shrimply-windows-x86_64.zip` dla Tumbleweed lub `shrimply-dev-windows-x86_64.zip` dla Dev) z [GitHub Releases](https://github.com/soirihiroka/shrimply/releases), rozpakuj je i uruchom `shrimply.exe` dla Tumbleweed lub `shrimply-dev.exe` dla Dev.
