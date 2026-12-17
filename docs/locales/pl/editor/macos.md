# macOS

## Wymagania

- **System operacyjny:** macOS 15 lub nowszy.
- **Sprzęt:** Mac z układem Apple Silicon.
- **Menedżer pakietów:** [Homebrew](https://brew.sh).

## Instalacja za pomocą Homebrew

Zainstaluj formułę cask dla Shrimply:

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Aby zaktualizować do najnowszej kompilacji:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
```

## Uwagi dotyczące platformy

- Formuła cask automatycznie usuwa atrybuty kwarantanny systemu macOS podczas
  instalacji i aktualizacji (Shrimply jest podpisany ad-hoc).
- W systemie macOS Shrimply domyślnie używa stylu okien Liquid Glass; styl można
  zmienić w **Ustawienia → Wygląd**.
