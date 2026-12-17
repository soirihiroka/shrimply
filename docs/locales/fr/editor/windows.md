# Windows

Les versions Windows sont prises en charge par la communauté.

## Configuration requise

- **Système d’exploitation :** Windows 10 ou ultérieur (x86-64).
- **GPU :** GPU NVIDIA (de Turing à Blackwell ; les GTX 900+ peuvent fonctionner) avec des pilotes NVIDIA à jour.
- **Gestionnaire de paquets :** [WinGet](https://aka.ms/getwinget) (inclus avec le Programme d’installation d’application Windows).

## Installer avec WinGet

Exécutez le script d’installation dans PowerShell pour enregistrer la source
WinGet de Shrimply et installer Shrimply Dev :

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Approuvez l’invite d’administrateur lors de la première installation avec le même
compte Windows, puis ouvrez un nouveau terminal pour utiliser `shrimply`.

Pour mettre à jour vers la dernière version :

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
```

### Archive portable

Vous pouvez également télécharger l’archive `.zip` Windows depuis
[GitHub Releases](https://github.com/soirihiroka/shrimply/releases), l’extraire
et exécuter `shrimply.exe`.
