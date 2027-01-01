# CMX 3600 EDL

Shrimply eksportuje listy decyzji montażowych CMX 3600 (`.edl`) dla
tradycyjnych przepływów pracy conform i korekcji kolorów. Shrimply nie importuje
plików `.edl`. Zobacz [Wymiana osi czasu](../interchange.md#media-handling), aby
poznać wymagania dotyczące lokalnych ścieżek mediów.

## Eksport

Wybierz **CMX 3600 EDL (`.edl`)** w menu **Eksportuj → Typ pliku**. Wymaga
pojedynczej włączonej ścieżki wideo z lokalnymi mediami, do 999 zdarzeń oraz
liczby klatek na sekundę wynoszącej 23,976, 24, 25, 29,97 lub 30 kl./s (kod
czasowy non-drop poniżej 24 godzin).

| Funkcja Shrimply | Status | Zawartość pliku EDL |
| --- | --- | --- |
| Pojedyncza włączona ścieżka wideo | Obsługiwane | Jedna ścieżka wideo (`V`) z kolejnymi numerami zdarzeń (`001`–`999`). Wiele ścieżek lub ścieżki dźwiękowe są odrzucane — użyj zamiast tego `.xml`, `.fcpxml`, `.kdenlive` lub `.otio`. |
| Cięcia, przerwy i przycięcia źródła | Obsługiwane | Kody czasowe wejścia/wyjścia źródła i nagrania oraz komentarze z adresami URL plików `* FROM CLIP NAME:` i `* FROM CLIP:`. |
| Przenikania na cięciach | Przybliżone | Przejścia między stykającymi się klipami są eksportowane jako kody edycji przenikania (`D`) z czasem trwania w klatkach. |
| Stała prędkość do przodu | Przybliżone | Stałe prędkości do przodu inne niż 1× są eksportowane jako wpisy pamięci ruchu `M2`. Odtwarzanie wstecz, stopklatka oraz zmienne rampy prędkości są odrzucane. |
| Komentarze osi czasu i znaczniki klipów | Przybliżone | Eksportowane jako komentarze `* LOC:` z kodem czasowym, nazwą koloru i tekstem. |
| Wyłączone ścieżki lub klipy | Nieeksportowane | Pomijane. |
| Ścieżki dźwiękowe, alternatywne strumienie, transformacje, krycie, efekty, generatory, tytuły, napisy i zwinięte sekwencje | Nieeksportowane | Pomijane (lub odrzucane w przypadku alternatywnych strumieni); dla bogatszych osi czasu użyj `.fcpxml`, `.xml`, `.kdenlive` lub `.otio`. |
