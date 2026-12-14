# DaVinci Resolve

Otwórz projekt DaVinci Resolve (`.drp`, wyeksportowany z Menedżera projektów) lub
oś czasu (`.drt`, wyeksportowaną z wybranej osi czasu). Jako alternatywne formaty
eksportu osi czasu z programu Resolve, Shrimply obsługuje również
[OpenTimelineIO](otio.md) (`.otio`),
[Final Cut Pro XML](final-cut-pro.md) (`.fcpxml`) oraz
[starszy format Final Cut Pro 7 XML](premiere.md) (`.xml`). Zobacz
[Importuj](../import.md#media-handling-on-import), aby uzyskać informacje o obsłudze plików MKV i WebM.

Konwertowane są wyłącznie wiersze oznaczone poniżej jako **Obsługiwane** i **Przybliżone**;
wszystkie pozostałe elementy są pomijane.

| Funkcja DaVinci Resolve | Status | Co otrzymujesz |
| --- | --- | --- |
| Wybór osi czasu | Przybliżone | Używa aktywnej osi czasu, jeśli zostanie rozpoznana, lub pierwszej osi czasu w przeciwnym razie. Wyeksportuj pojedyncze pliki `.drt`, aby zaimportować inne osie czasu. |
| Nazwa projektu, klatki na sekundę i rozmiar płótna | Obsługiwane | Pobierane z osi czasu (w przypadku braku nazwy używana jest nazwa projektu Resolve). |
| Ścieżki wideo i dźwięku | Obsługiwane | Importowane w kolejności. |
| Flagi ścieżek (widoczność, wyciszenie, blokada, trasowanie) | Nieimportowane | Pomijane. |
| Klipy, pozycje cięć, przerwy i przycięcia źródła | Obsługiwane | Zachowywane są pozycje względem początku osi czasu, przycięcia źródła, indeks strumienia oraz liczba klatek na sekundę materiału. |
| Nakładające się klipy | Przybliżone | Przenoszone na sąsiednie ścieżki. |
| Odwołania do multimediów opartych na plikach | Obsługiwane | Ścieżki lokalne są rozwiązywane, a pliki offline zachowują swoje ścieżki w celu ponownego powiązania. Klipy bez źródła plikowego są pomijane. |
| Klipy złożone i zagnieżdżone osie czasu | Przybliżone | Stają się zwiniętymi sekwencjami. Zagnieżdżone osie czasu o innej liczbie klatek na sekundę lub innym rozmiarze płótna są dopasowywane do projektu nadrzędnego; klipy krótsze niż jedna klatka wyjściowa po dopasowaniu są pomijane. |
| Zmiana czasu trwania i zmiany prędkości | Nieimportowane | Pomijane; klipy są odtwarzane ze zwykłą prędkością. |
| Przejścia i elementy osi czasu niebędące klipami | Nieimportowane | Pomijane. |
| Efekty, napisy i kompozycje Fusion oraz korekcja kolorów | Nieimportowane | Pomijane. |
| Napisy | Nieimportowane | Pomijane. |
| Znaczniki klipów | Nieimportowane | Pomijane. |
| Efekty dźwiękowe i trasowanie Fairlight | Nieimportowane | Pomijane. |
