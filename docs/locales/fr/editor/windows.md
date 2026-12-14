# Windows

Windows est actuellement pris en charge par la communauté.

## Configuration requise

* **Système d’exploitation** : Windows 10 ou ultérieur (x86_64).
* **GPU** : un GPU NVIDIA compatible (de Turing à Blackwell ; les GTX 900+ peuvent fonctionner) avec des pilotes NVIDIA à jour.

## Installation

### WinGet

Exécutez ceci dans PowerShell avec [WinGet](https://aka.ms/getwinget) installé.

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Lors de la première utilisation, approuvez l’invite d’administrateur avec le même compte Windows. Le [script d’installation](https://shrimply.pages.dev/install.ps1) vérifie le SHA-256 du certificat du catalogue avant de lui faire confiance sur cet ordinateur et d’enregistrer la source Shrimply. WinGet installe ensuite Shrimply Dev pour votre compte. Ouvrez un nouveau terminal pour exécuter `shrimply`.

Pour mettre à jour Shrimply Dev, exécutez

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### ZIP portable

Téléchargez l’archive ZIP Windows depuis [GitHub Releases](https://github.com/soirihiroka/shrimply/releases), extrayez-la et exécutez `shrimply.exe`.
