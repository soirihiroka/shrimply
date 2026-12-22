# Serwery

Shrimply edytuje i eksportuje materiały lokalnie bez żadnego serwera. Dwa
opcjonalne serwery hostowane samodzielnie — oba konfigurowane w
**Ustawienia → Serwery** — dodają wspólną edycję i zdalną inferencję na GPU.

| Serwer | Sekcja ustawień | Przeznaczenie | Domyślny port | Logowanie |
| --- | --- | --- | --- | --- |
| [Serwer projektów](project-server.md) | Serwery projektów | Współdzielone projekty, historia rewizji, synchronizowane multimedia i przekazywanie przechwytywania na żywo | `27486` | Nazwa użytkownika i hasło |
| [Serwer obliczeniowy](compute-server.md) | Serwery inferencji | Mowa na tekst, tekst na mowę, konwersja głosu, OCR w podglądzie, segmentacja SAM 2, śledzenie kamery 3D i generowanie wideo | `27487` | Brak (zaufana sieć lub proxy) |

## Który serwer uruchomić

- Samodzielna edycja lokalna nie wymaga żadnego z serwerów.
- Uruchom [Serwer projektów](project-server.md), aby współpracować na
  współdzielonych osiach czasu, synchronizować multimedia między komputerami
  lub zarządzać rewizjami projektów z poziomu [CLI](../editor/cli.md).
- Uruchom [Serwer obliczeniowy](compute-server.md) na maszynie Linux x86-64
  (z GPU NVIDIA dla modeli CUDA lub tylko na CPU dla obsługiwanych modeli) i
  dodaj go w **Ustawienia → Serwery → Serwery inferencji**. Aby generować wideo
  i dźwięk w chmurze bez hostowania serwera, użyj
  [klucza API Google AI](../editor/integrations/google-ai.md).

Aby zbudować lub uruchomić dowolny z serwerów ze źródeł, zobacz
[Rozwój serwerów](development.md).
