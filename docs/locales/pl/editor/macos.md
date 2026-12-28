# macOS

## Wymagania

- **System operacyjny:** macOS 15 lub nowszy.
- **Sprzęt:** Apple Silicon lub Intel Mac z obsługą Metal i VideoToolbox.

## Instalacja na Macu z procesorem Intel

Pobierz archiwum `macos-x86_64.zip` dla swojego kanału ze strony [Wydania](https://github.com/soirihiroka/shrimply/releases), rozpakuj je i przenieś aplikację do folderu Aplikacje. Te kompilacje używają podpisywania ad-hoc. Opcjonalne pakiety RED i Blackmagic RAW są dostępne wyłącznie dla procesorów Apple Silicon w systemie macOS.

## Instalacja za pomocą Homebrew (Apple Silicon)

Zainstaluj Shrimply Tumbleweed (kompilacje ciągłe z gałęzi `main`):

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Aby zainstalować Shrimply Dev (aktywne kompilacje rozwojowe z gałęzi `dev`) obok Tumbleweed jako `Shrimply Dev.app`:

```console
$ brew install --cask soirihiroka/tap/shrimply-dev
```

Aby zaktualizować do najnowszych kompilacji:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
$ brew upgrade --cask soirihiroka/tap/shrimply-dev
```

## Uwagi dotyczące platformy

- Oba pakiety cask automatycznie usuwają atrybuty kwarantanny macOS podczas instalacji i aktualizacji (Shrimply jest podpisany ad-hoc).
- Shrimply domyślnie używa stylu okna Liquid Glass w systemie macOS; możesz zmienić styl w **Ustawienia → Wygląd**.
