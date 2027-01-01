# macOS

## Requisiti

- **Sistema operativo:** macOS 15 o successivo.
- **Hardware:** Mac con Apple Silicon o Intel con Metal e VideoToolbox.

## Installazione sui Mac Intel

Scarica l'archivio `macos-x86_64.zip` per il tuo canale da [Releases](https://github.com/soirihiroka/shrimply/releases), decomprimilo e sposta l'app in Applicazioni. Queste build utilizzano una firma ad-hoc. I download opzionali per RED e Blackmagic RAW sono disponibili solo per Apple Silicon su macOS.

## Installazione con Homebrew (Apple Silicon)

Installa Shrimply Tumbleweed (build rolling da `main`):

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Per installare Shrimply Dev (build di sviluppo attivo da `dev`) insieme a Tumbleweed come `Shrimply Dev.app`:

```console
$ brew install --cask soirihiroka/tap/shrimply-dev
```

Per aggiornare alle build più recenti:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
$ brew upgrade --cask soirihiroka/tap/shrimply-dev
```

## Note sulla piattaforma

- Entrambi i cask rimuovono automaticamente gli attributi di quarantena di macOS durante l'installazione e l'aggiornamento (Shrimply utilizza una firma ad-hoc).
- Per impostazione predefinita Shrimply utilizza lo stile finestra Liquid Glass su macOS; cambia stile in **Impostazioni → Aspetto**.
