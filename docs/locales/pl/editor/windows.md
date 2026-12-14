# Windows

System Windows jest obecnie wspierany przez społeczność.

## Wymagania

* **System operacyjny**: Windows 10 lub nowszy (x86_64).
* **GPU**: zgodna karta graficzna NVIDIA (od architektury Turing do Blackwell;
  modele GTX 900+ mogą działać) z aktualnymi sterownikami NVIDIA.

## Instalacja

### WinGet

Uruchom to polecenie w PowerShell z zainstalowanym narzędziem [WinGet](https://aka.ms/getwinget).

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Przy pierwszym użyciu zatwierdź monit administratora na tym samym koncie systemu
Windows. [Skrypt instalacyjny](https://shrimply.pages.dev/install.ps1)
sprawdza sumę SHA-256 certyfikatu katalogu przed dodaniem go do zaufanych na tym
komputerze i zarejestrowaniem źródła Shrimply. Następnie WinGet instaluje Shrimply
Dev dla Twojego konta. Otwórz nowy terminal, aby uruchomić `shrimply`.

Aby zaktualizować Shrimply Dev, uruchom

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### Przenośne archiwum ZIP

Pobierz archiwum ZIP dla systemu Windows z serwisu [GitHub Releases](https://github.com/soirihiroka/shrimply/releases),
rozpakuj je i uruchom `shrimply.exe`.
