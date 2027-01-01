# Adobe Premiere Pro

Shrimply importuje natywne projekty Premiere Pro (`.prproj`) oraz starsze pliki
Final Cut Pro 7 XML (`.xml`, element główny `xmeml`), a także eksportuje FCP7
XML (`.xml`) dla Premiere Pro. W Premiere Pro wybierz **Plik → Eksport → Final
Cut Pro XML**, aby wyeksportować sekwencję (zobacz
[przewodnik Adobe po eksporcie XML](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html)).
Starsze pliki `xmeml` z innych edytorów, w tym z DaVinci Resolve, podlegają tym
samym zasadom. Informacje o obsłudze ścieżek mediów oraz formatów MKV i WebM
znajdziesz w sekcji [Wymiana osi czasu](../interchange.md#media-handling).

## Import

Konwertowane są wyłącznie wiersze oznaczone jako **Obsługiwane** oraz
**Przybliżone**; wszystko inne jest pomijane.

| Funkcja Premiere Pro | Status | Efekt importu |
| --- | --- | --- |
| Wybór sekwencji | Przybliżone | Importowana jest tylko pierwsza sekwencja z pliku. Wyeksportuj pojedynczą sekwencję do XML, aby wybrać inną. |
| Nazwa projektu, klatki na sekundę i rozmiar płótna | Obsługiwane | Pobierane z sekwencji. Jeśli brakuje wymiarów, używany jest domyślny rozmiar płótna Shrimply. |
| Ścieżki wideo i dźwiękowe | Obsługiwane | Kolejność ścieżek oraz stan włączenia/wyciszenia zostają zachowane. |
| Rozdzielone ścieżki stereo (`.xml`) | Obsługiwane | Sparowane ścieżki kanałów stereo wyeksportowane przez Premiere są łączone z powrotem w jedną ścieżkę. |
| Klipy, cięcia, przerwy, przycięcia, indeks strumienia i włączenie klipów | Obsługiwane | Klipy wideo, obrazów i dźwięku powiązane z plikami zachowują zakres na osi czasu, przycięcia źródła, czas trwania, indeks strumienia (`.xml`), połączone grupy A/V (`.xml`) oraz stan włączenia/wyciszenia. |
| Nakładające się klipy | Przybliżone | Przenoszone na sąsiednie ścieżki. |
| Lokalne ścieżki mediów | Obsługiwane | Rozwiązywane na podstawie projektu lub pliku XML. Natywny format `.prproj` korzysta również z zapisanych ścieżek względnych, gdy projekt i media są przenoszone razem. Pliki offline zachowują swoje ścieżki do ponownego połączenia. |
| Stała prędkość, odtwarzanie wstecz i stopklatka | Przybliżone | Prędkość do przodu, odtwarzanie wstecz oraz stopklatki są importowane zarówno w `.prproj`, jak i w `.xml` (`Time Remap`). Zmienne rampy prędkości są pomijane. |
| Przejścia | Przybliżone | Przejścia cięć (Cross Fade, Fade Through Color, Wipe, Iris, Clock Wipe, Slide, Push, Zoom, Spin, Flip, przenikania dźwięku) oraz zanikania na krawędziach są przybliżane zarówno w `.prproj`, jak i w `.xml`. |
| Transformacja, przycinanie, krycie i tryby mieszania (`.xml`) | Przybliżone | Basic Motion (pozycja, skala, obrót, punkt zakotwiczenia), Crop, Krycie (włącznie z klatkami kluczowymi) oraz tryby mieszania `<compositeMode>` są importowane z `.xml`. Pomijane w `.prproj`. |
| Poziomy dźwięku, panorama i popularne filtry (`.xml`) | Przybliżone | Poziomy dźwięku, panorama dźwięku (włącznie z klatkami kluczowymi) oraz rozpoznane filtry wideo/dźwięku są przybliżane z `.xml`. Pomijane w `.prproj`. |
| Zagnieżdżone sekwencje, plansze kolorów, pasy i tytuły tekstowe (`.xml`) | Przybliżone | Zagnieżdżone elementy `<sequence>` stają się zwiniętymi sekwencjami; generatory Color Matte, Bars i Text stają się tłami lub edytowalnymi klipami tekstowymi w `.xml`. Pomijane w `.prproj`. |
| Znaczniki sekwencji i klipów (`.xml`) | Przybliżone | Znaczniki sekwencji stają się komentarzami dopasowanymi kolorystycznie; znaczniki klipów przypisują się do klipów w `.xml`. Pomijane w `.prproj`. |
| Klipy wielokamerowe, ścieżki danych, napisy i routing miksera | Nieimportowane | Pomijane. |

## Eksport

Wybierz **Final Cut Pro 7 XML (`.xml`)** w menu **Eksportuj → Typ pliku**.
Wymaga całkowitej liczby klatek na sekundę lub standardu NTSC.

| Funkcja Shrimply | Status | Co otrzymuje Premiere Pro |
| --- | --- | --- |
| Ustawienia sekwencji, ścieżki, cięcia, przycięcia i indeks strumienia | Obsługiwane | Rozmiar płótna, klatkaż, ścieżki wideo/dźwięku, włączenie ścieżek i klipów, powiązane grupy A/V (`<link>`) oraz indeks strumienia `<sourcetrack>`. |
| Stała prędkość, odtwarzanie wstecz i stopklatka | Obsługiwane | Eksportowane jako `Time Remap` (wartość procentowa `speed` i flaga `reverse`). Zmienne rampy prędkości są pomijane. |
| Przejścia cięć i zanikania na krawędziach | Przybliżone | Przejścia cięć między stykającymi się klipami oraz zanikania wejścia/wyjścia klipu są eksportowane jako elementy `<transitionitem>`. |
| Transformacja, przycinanie, krycie i tryby mieszania | Przybliżone | Basic Motion (skala, obrót, środek, punkt zakotwiczenia), Crop oraz Krycie są eksportowane z klatkami kluczowymi; tryby mieszania są eksportowane przez `<compositeMode>`. |
| Modyfikatory obrazu i dźwięku | Przybliżone | Rozpoznane modyfikatory wideo (rozmycie, wyostrzenie, winieta, odwrócenie, poświata, kluczowanie kolorem/luminancją, korekcja/gradacja kolorów, LUT, odbicie lustrzane, pikselizacja, posteryzacja, próg, płaskorzeźba, wykrywanie krawędzi, zniekształcenie obiektywu, ziarno filmu, cień) oraz modyfikatory dźwięku (filtr dolno-/górnoprzepustowy, wysokość dźwięku, korektor, kompresor, limiter, bramka szumów, echo, chorus, tremolo, pogłos, przesterowanie, głośność loudness) są eksportowane jako węzły `<filter>` z parametrami w klatkach kluczowych. |
| Wzmocnienie dźwięku i panorama | Przybliżone | Połączone wzmocnienie klipu i ścieżki jest eksportowane jako Audio Levels (z klatkami kluczowymi); panorama jest eksportowana jako Audio Pan (z klatkami kluczowymi). |
| Generatory i klipy tekstowe | Przybliżone | Klipy Jednolitego koloru, Wzorca testowego, Białego szumu i Tekstu są eksportowane jako elementy `<generatoritem>`. |
| Zwinięte sekwencje | Przybliżone | Eksportowane jako zagnieżdżone elementy `<sequence>` wewnątrz `<clipitem>`. |
| Komentarze osi czasu i znaczniki klipów | Przybliżone | Eksportowane jako dopasowane kolorystycznie elementy `<marker>` sekwencji i klipów. |
| Napisy i maski efektów | Nieeksportowane | Pomijane; eksportuj napisy osobno przez [Eksport](../export.md#captions-and-plain-text). |
