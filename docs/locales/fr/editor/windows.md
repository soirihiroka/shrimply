# Windows

Les versions Windows sont prises en charge par la communauté.

## Configuration requise

- **Système d’exploitation :** Windows 10 ou ultérieur (x86-64).
- **GPU :** GPU NVIDIA (de Turing à Blackwell ; les GTX 900+ peuvent fonctionner) avec des pilotes NVIDIA à jour.
- **Gestionnaire de paquets :** [WinGet](https://aka.ms/getwinget) (inclus avec le Programme d’installation d’application Windows).

## Installer avec WinGet

Exécutez le script d'installation dans PowerShell pour enregistrer la source WinGet de Shrimply et installer Shrimply Tumbleweed (versions en continu depuis `main`) :

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Pour installer Shrimply Dev (versions de développement actif depuis `dev`) aux côtés de Tumbleweed (expose `shrimply-dev`) :

```powershell
irm https://shrimply.pages.dev/install-dev.ps1 | iex
```

Approuvez l'invite d'administrateur lors de la première installation avec le même compte Windows, puis ouvrez un nouveau terminal pour utiliser `shrimply` (ou `shrimply-dev`).

Pour mettre à jour vers les dernières versions :

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### Archive portable

Sinon, téléchargez l'archive Windows `.zip` (`shrimply-windows-x86_64.zip` pour Tumbleweed ou `shrimply-dev-windows-x86_64.zip` pour Dev) depuis [GitHub Releases](https://github.com/soirihiroka/shrimply/releases), extrayez-la et exécutez `shrimply.exe` pour Tumbleweed ou `shrimply-dev.exe` pour Dev.
