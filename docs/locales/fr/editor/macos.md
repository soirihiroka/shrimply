# macOS

## Configuration requise

- **Système d’exploitation :** macOS 15 ou ultérieur.
- **Matériel :** Mac Apple Silicon ou Intel.

## Installer sur un Mac Intel

Téléchargez le fichier `macos-x86_64.zip` depuis les [versions](https://github.com/soirihiroka/shrimply/releases), décompressez-le et déplacez l’application dans Applications.

## Installer avec Homebrew (Apple Silicon)

Installez le cask Shrimply :

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Pour mettre à jour vers la dernière version :

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
```

## Notes spécifiques à la plateforme

- Le cask supprime automatiquement les attributs de quarantaine de macOS lors de
  l’installation et de la mise à jour (Shrimply dispose d’une signature ad-hoc).
- Shrimply utilise par défaut le style de fenêtre Liquid Glass sur macOS ;
  modifiez les styles dans **Paramètres → Apparence**.
