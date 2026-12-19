# macOS

## Voraussetzungen

- **Betriebssystem:** macOS 15 oder neuer.
- **Hardware:** Mac mit Apple Silicon oder Intel.

## Installation auf Intel-Macs

Lade das Archiv `macos-x86_64.zip` von der [Releases-Seite](https://github.com/soirihiroka/shrimply/releases) herunter, entpacke es und verschiebe die App in den Ordner „Programme“.

## Mit Homebrew installieren (Apple Silicon)

Installiere das Shrimply-Cask:

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Um auf den neuesten Build zu aktualisieren:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
```

## Plattformhinweise

- Das Cask entfernt die macOS-Quarantäne-Attribute bei der Installation und beim
  Aktualisieren automatisch (Shrimply ist Ad-hoc-signiert).
- Shrimply verwendet unter macOS standardmäßig den Fensterstil Liquid Glass;
  du kannst den Stil unter **Einstellungen → Erscheinungsbild** ändern.
