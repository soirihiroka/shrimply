# macOS

## Configuration requise

- **Système d’exploitation :** macOS 15 ou ultérieur.
- **Matériel :** Mac Apple Silicon.
- **Gestionnaire de paquets :** [Homebrew](https://brew.sh).

## Installer avec Homebrew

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
