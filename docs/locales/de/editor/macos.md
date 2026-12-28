# macOS

## Voraussetzungen

- **Betriebssystem:** macOS 15 oder neuer.
- **Hardware:** Apple Silicon oder Intel Mac mit Metal und VideoToolbox.

## Installation auf Intel-Macs

Lade das `macos-x86_64.zip`-Archiv für deinen Kanal von [Releases](https://github.com/soirihiroka/shrimply/releases) herunter, entpacke es und verschiebe die App in den Ordner „Programme“. Diese Builds verwenden Ad-hoc-Signierung. Die optionalen Downloads für RED und Blackmagic RAW sind unter macOS nur für Apple Silicon verfügbar.

## Mit Homebrew installieren (Apple Silicon)

Installiere Shrimply Tumbleweed (fortlaufende Builds aus `main`):

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Um Shrimply Dev (aktive Entwicklungs-Builds aus `dev`) parallel zu Tumbleweed als `Shrimply Dev.app` zu installieren:

```console
$ brew install --cask soirihiroka/tap/shrimply-dev
```

Um auf die neuesten Builds zu aktualisieren:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
$ brew upgrade --cask soirihiroka/tap/shrimply-dev
```

## Plattformhinweise

- Beide Casks entfernen die macOS-Quarantäneattribute beim Installieren und Aktualisieren automatisch (Shrimply ist Ad-hoc-signiert).
- Shrimply verwendet unter macOS standardmäßig den Fensterstil „Liquid Glass“; du kannst den Stil unter **Einstellungen → Erscheinungsbild** ändern.
