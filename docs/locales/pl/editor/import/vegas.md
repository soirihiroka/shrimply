# VEGAS Pro

Otwórz projekt Sony lub MAGIX VEGAS Pro (`.veg`) razem z jego mediami
źródłowymi. Jeśli projekt został przeniesiony z systemu Windows, zachowaj pliki
multimedialne w tych samych folderach względem pliku `.veg`. Informacje o
obsłudze formatów MKV i WebM znajdziesz w sekcji
[Import](../import.md#media-handling-on-import).

Konwertowane są wyłącznie wiersze oznaczone jako **Obsługiwane** oraz
**Przybliżone**; wszystko inne jest pomijane. Projekt musi zawierać co najmniej
jedno obsługiwane zdarzenie powiązane z plikiem, aby można go było
przekonwertować.

| Funkcja VEGAS Pro | Status | Efekt importu |
| --- | --- | --- |
| Rozmiar płótna i klatki na sekundę | Obsługiwane | Pobierane z ustawień projektu VEGAS; granice zdarzeń są przyciągane do siatki klatek projektu. |
| Ścieżki wideo i dźwiękowe | Obsługiwane | Kolejność ścieżek oraz stany wyciszenia ścieżek zostają zachowane. |
| Nakładające się zdarzenia na jednej ścieżce | Przybliżone | Umieszczane na sąsiednich ścieżkach. |
| Zdarzenia wideo, dźwięku i obrazów nieruchomych powiązane z plikami | Obsługiwane | Cięcia, przycięcia, aktywne ujęcia i grupy zdarzeń są przenoszone; zgrupowane kanały dźwięku przestrzennego współdzielą jeden klip dźwiękowy. |
| Prędkość odtwarzania i odwrócone podklipy | Przybliżone | Konwertowane; porównaj granice podklipów ze zmienioną prędkością i odwróconych z oryginalną osią czasu. |
| Krycie zdarzenia, wzmocnienie i zanikania na krawędziach | Przybliżone | Konwertowane; sprawdź poziomy i krzywe zanikania w porównaniu z oryginalnym miksem. |
| Znaczniki i regiony | Przybliżone | Stają się komentarzami na osi czasu z zachowaniem tekstu i zakresu. |
| Tytuły, wygenerowane multimedia i zagnieżdżone projekty `.veg` | Nieimportowane | Pomijane; przed konwersją wyrenderuj je w VEGAS do plików multimedialnych. |
| Pan/crop, ruch ścieżki, efekty, pętle, obwiednie i routing miksera | Nieimportowane | Pomijane; przed konwersją wyrenderuj w VEGAS zdarzenia z rozbudowanymi efektami. |
