# macOS

## Configuration requise

- **Système d'exploitation :** macOS 15 ou ultérieur.
- **Matériel :** Mac Apple Silicon ou Intel avec Metal et VideoToolbox.

## Installer sur un Mac Intel

Téléchargez l'archive `macos-x86_64.zip` correspondant à votre canal depuis [Releases](https://github.com/soirihiroka/shrimply/releases), décompressez-la et déplacez l'application dans Applications. Ces versions utilisent une signature ad hoc. Les téléchargements facultatifs RED et Blackmagic RAW sont uniquement disponibles pour Apple Silicon sur macOS.

## Installer avec Homebrew (Apple Silicon)

Installez Shrimply Tumbleweed (versions en continu depuis `main`) :

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Pour installer Shrimply Dev (versions de développement actif depuis `dev`) aux côtés de Tumbleweed en tant que `Shrimply Dev.app` :

```console
$ brew install --cask soirihiroka/tap/shrimply-dev
```

Pour mettre à jour vers les dernières versions :

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
$ brew upgrade --cask soirihiroka/tap/shrimply-dev
```

## Notes spécifiques à la plateforme

- Les deux casks suppriment automatiquement les attributs de quarantaine macOS lors de l'installation et de la mise à niveau (Shrimply utilise une signature ad hoc).
- Shrimply utilise par défaut le style de fenêtre Liquid Glass sur macOS ; modifiez le style dans **Paramètres → Apparence**.
