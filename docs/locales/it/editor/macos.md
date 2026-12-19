# macOS

## Requisiti

- **Sistema operativo:** macOS 15 o successivo.
- **Hardware:** Mac con Apple Silicon o Intel.

## Installazione sui Mac Intel

Scarica il file `macos-x86_64.zip` dalla pagina delle [versioni](https://github.com/soirihiroka/shrimply/releases), estrailo e sposta l’app in Applicazioni.

## Installazione con Homebrew (Apple Silicon)

Installa il cask di Shrimply:

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Per aggiornare all'ultima build:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
```

## Note sulla piattaforma

- Il cask rimuove automaticamente gli attributi di quarantena di macOS durante
  l'installazione e l'aggiornamento (Shrimply è firmato in modalità ad-hoc).
- Su macOS Shrimply utilizza per impostazione predefinita lo stile finestra
  Liquid Glass; cambia stile in **Impostazioni → Aspetto**.
