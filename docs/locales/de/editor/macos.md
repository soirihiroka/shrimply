# macOS

## Voraussetzungen

- **Betriebssystem:** macOS 15 oder neuer.
- **Hardware:** Apple-Silicon-Mac.
- **Paketmanager:** [Homebrew](https://brew.sh).

## Mit Homebrew installieren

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
