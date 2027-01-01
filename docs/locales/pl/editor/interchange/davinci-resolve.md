# DaVinci Resolve

Shrimply importuje natywne projekty DaVinci Resolve (`.drp`, wyeksportowane z
Menedżera projektów) oraz osie czasu (`.drt`, wyeksportowane z wybranej osi
czasu). Aby uzyskać większą wierność efektów, znaczników i prędkości — lub
wyeksportować montaż z powrotem do DaVinci Resolve — użyj
[OpenTimelineIO](otio.md) (`.otio`),
[Final Cut Pro XML](final-cut-pro.md) (`.fcpxml`),
[Final Cut Pro 7 XML](premiere.md) (`.xml`) albo
[CMX 3600 EDL](edl.md) (`.edl`). Zobacz
[Wymiana osi czasu](../interchange.md#media-handling), aby uzyskać informacje o
obsłudze ścieżek mediów oraz plików MKV i WebM.

## Import (`.drp` / `.drt`)

Konwertowane są wyłącznie wiersze oznaczone poniżej jako **Obsługiwane** i
**Przybliżone**; wszystkie pozostałe elementy są pomijane.

| Funkcja DaVinci Resolve | Status | Co otrzymujesz |
| --- | --- | --- |
| Wybór osi czasu | Przybliżone | Używa aktywnej osi czasu, jeśli zostanie rozpoznana, lub pierwszej osi czasu w przeciwnym razie. Wyeksportuj pojedyncze pliki `.drt`, aby zaimportować inne osie czasu. |
| Nazwa projektu, klatki na sekundę i rozmiar płótna | Obsługiwane | Pobierane z osi czasu (w przypadku braku nazwy używana jest nazwa projektu Resolve). |
| Ścieżki wideo i dźwięku | Obsługiwane | Importowane w kolejności. |
| Flagi ścieżek (widoczność, wyciszenie, blokada, trasowanie) | Nieimportowane | Pomijane. |
| Klipy, pozycje cięć, przerwy, przycięcia i włączenie klipów | Obsługiwane | Zachowywane są pozycje względem początku osi czasu, przycięcia źródła, indeks strumienia, liczba klatek na sekundę materiału oraz stan włączenia klipu. |
| Nakładające się klipy | Przybliżone | Przenoszone na sąsiednie ścieżki. |
| Odwołania do multimediów opartych na plikach | Obsługiwane | Ścieżki lokalne są rozwiązywane, a pliki offline zachowują swoje ścieżki w celu ponownego powiązania. Klipy bez źródła plikowego są pomijane. |
| Klipy złożone i zagnieżdżone osie czasu | Przybliżone | Stają się zwiniętymi sekwencjami. Zagnieżdżone osie czasu o innej liczbie klatek na sekundę lub innym rozmiarze płótna są dopasowywane do projektu nadrzędnego; klipy krótsze niż jedna klatka wyjściowa po dopasowaniu są pomijane. |
| Przejścia (`Sm2TiTransition`) | Przybliżone | Przejścia wideo i dźwiękowe między stykającymi się klipami stają się pasującymi przejściami cięć Shrimply; przejścia na krawędziach stają się zanikaniami wejścia lub wyjścia. |
| Napisy (`SubtitleTrackVec`) | Przybliżone | Elementy napisów w zwykłym tekście są importowane jako napisy Shrimply z domyślnym stylem; nieczytelne elementy napisów są pomijane. |
| Zmiana czasu trwania i zmiany prędkości | Nieimportowane | Pomijane; klipy są odtwarzane ze zwykłą prędkością. Wyeksportuj `.otio` lub `.fcpxml` z Resolve, aby przenieść zmiany prędkości. |
| Efekty, napisy i kompozycje Fusion oraz korekcja kolorów | Nieimportowane | Pomijane. |
| Znaczniki klipów | Nieimportowane | Pomijane. Wyeksportuj `.otio`, `.fcpxml` lub `.xml` z Resolve, aby przenieść znaczniki. |
| Efekty dźwiękowe i trasowanie Fairlight | Nieimportowane | Pomijane. |

## Eksport do DaVinci Resolve

Shrimply nie zapisuje natywnych baz danych `.drp` ani `.drt`. Aby wysłać oś
czasu Shrimply do DaVinci Resolve, wyeksportuj jeden z obsługiwanych przez
Resolve formatów wymiany w menu **Eksportuj → Typ pliku**:

- **[Final Cut Pro XML](final-cut-pro.md)** (`.fcpxml`) — Najlepsza ogólna
  wierność dla klatek kluczowych, transformacji, przycinania, trybów mieszania,
  zmiany czasu trwania, tytułów, napisów i popularnych efektów.
- **[Final Cut Pro 7 XML](premiere.md)** (`.xml`) — Dobra alternatywa dla osi
  czasu o całkowitej liczbie klatek lub NTSC z powiązanymi grupami A/V i
  klatkami kluczowymi.
- **[OpenTimelineIO](otio.md)** (`.otio`) — Czysta struktura montażu, zwinięte
  sekwencje, stała prędkość i znaczniki.
- **[CMX 3600 EDL](edl.md)** (`.edl`) — Cięcia, przenikania i znaczniki na
  jednej ścieżce dla tradycyjnych przepływów pracy conform.
