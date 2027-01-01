# Google AI

Podłącz klucz API Google AI, aby uruchamiać chmurowe klipy Generowanie wideo i
Generowanie dźwięku bez hostowania lokalnego
[serwera obliczeniowego](../../servers/compute-server.md). Informacje o własnym
serwerze mowy, segmentacji, śledzenia kamery 3D, OCR i lokalnego generowania
znajdziesz w sekcji [Lokalne AI](local-ai.md).

## Konfiguracja klucza API

Otwórz **Ustawienia → Integracje → Google AI** i wklej klucz API Google AI albo
ustaw zmienną środowiskową `GEMINI_API_KEY` przed uruchomieniem Shrimply. Po
skonfigurowaniu klucza Shrimply automatycznie pobiera listę dostępnych modeli
generowania wideo i dźwięku Google AI.

## Generowanie wideo i dźwięku

Na ścieżce wideo lub audio wybierz **Dodaj → Dodaj klip… → Generowanie wideo**
lub **Generowanie dźwięku**. Wybierz model Google AI na karcie Efekt w
Inspektorze, wpisz prompt oraz ewentualne referencyjne klipy mediów i kliknij
**Wygeneruj** (**Wygeneruj ponownie** zastępuje wygenerowany klip).
