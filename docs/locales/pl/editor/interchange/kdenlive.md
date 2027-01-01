# Kdenlive

Shrimply importuje i eksportuje pliki projektów Kdenlive (`.kdenlive`, MLT XML).
Import używa oryginalnych ścieżek do mediów i pomija pliki proxy; eksport
zapisuje samodzielny projekt `.kdenlive` wskazujący na lokalne pliki mediów.
Informacje o obsłudze ścieżek mediów oraz formatów MKV i WebM znajdują się w
sekcji [Wymiana osi czasu](../interchange.md#media-handling).

Przenoszone są wyłącznie wiersze oznaczone jako **Obsługiwane** i
**Przybliżone**; wszystko inne jest pomijane.

## Projekt i oś czasu

| Funkcja Kdenlive | Import | Eksport | Uwagi |
| --- | --- | --- | --- |
| Klatki na sekundę i rozmiar płótna | Obsługiwane | Obsługiwane | Odczytywane i zapisywane w elemencie `<profile>` MLT. |
| Proporcje pikseli, tryb skanowania, metadane koloru, nazwa profilu i ustawienia dźwięku | Nieimportowane | Nieeksportowane | Shrimply zachowuje własne wartości domyślne przy imporcie, a przy eksporcie zapisuje progresywne metadane 709 o kwadratowych pikselach. |
| Nazwa projektu | Przybliżone | Obsługiwane | Import używa nazwy pliku `.kdenlive`; eksport zapisuje nazwę projektu Shrimply w traktorze głównej sekwencji. |
| Kolejność ścieżek wideo i dźwięku | Obsługiwane | Obsługiwane | Czarne ścieżki i ścieżki podglądu osi czasu są pomijane przy imporcie; eksport tworzy standardowy `black_track` oraz traktory ścieżek dźwięku i wideo. |
| Stan włączenia ścieżki | Obsługiwane | Obsługiwane | Mapowany z i do atrybutu `hide` w MLT (`audio`, `video` lub `both`). |
| Wzmocnienie dźwięku ścieżki | Przybliżone | Obsługiwane | Stałe filtry `volume` / `gain` ścieżki są mapowane bezpośrednio z i do wzmocnienia ścieżki dźwiękowej Shrimply. |
| Przerwy, pozycje klipów, przycięcia początku/końca i czasy trwania źródeł | Obsługiwane | Obsługiwane | Pozycje, przerwy `<blank>` oraz włączne przycięcia MLT `in`/`out` są zgodne z liczbą klatek na sekundę projektu. |
| Oba pasy jednej ścieżki Kdenlive | Przybliżone | Nieeksportowane | Przy imporcie każdy niepusty pas staje się osobną ścieżką, a miksy między pasami są odrzucane. |
| Zagnieżdżone sekwencje | Przybliżone | Przybliżone | Użyte zagnieżdżone sekwencje stają się zwiniętymi sekwencjami przy imporcie oraz zagnieżdżonymi sekwencjami `<tractor>` w `main_bin` przy eksporcie. |
| Miksy, przenikania, wycierania i kompozycje | Nieimportowane | Nieeksportowane | Miksy i kompozycje na poziomie ścieżki są pomijane; zanikania na krawędziach klipów są obsługiwane (zobacz Efekty wideo/dźwiękowe poniżej). |
| Prowadnice osi czasu i znaczniki klipów | Przybliżone | Przybliżone | Prowadnice sekwencji i kolory kategorii są mapowane z i do komentarzy osi czasu; znaczniki klipów są przypisywane przez `kdenlive:markers`. Prowadnice punktowe mają długość jednej klatki przy imporcie. |
| Grupy klipów, strefy, notatki, foldery kosza, miniatury i nieużywane klipy w koszu | Nieimportowane | Nieeksportowane | Odrzucane. |

## Media i generatory

| Źródło Kdenlive | Import | Eksport | Uwagi |
| --- | --- | --- | --- |
| Pliki wideo i dźwiękowe | Obsługiwane | Obsługiwane | Zachowuje wybrany strumień wideo/dźwięku (`vstream`/`astream`) oraz stan wyłączenia klipu. |
| JPEG, PNG, WebP, BMP, TIFF, GIF, SVG i PDF | Obsługiwane | Obsługiwane | Importowane jako obrazy (pierwsza strona dla PDF); eksportowane jako lokalni producenci `avformat`. |
| Obrazy warstwowe Krita i PSD | Obsługiwane | Obsługiwane | Warstwy są importowane ze skalowaniem metodą najbliższego sąsiada. |
| Stała prędkość, odtwarzanie wstecz i zachowanie wysokości dźwięku | Obsługiwane | Obsługiwane | Przenoszone przez MLT `timewarp` (`warp_speed`, `warp_resource`, `warp_pitch`). Stopklatki są eksportowane z filtrem MLT `freeze`. |
| Zmienna prędkość (mapowanie czasu) | Nieimportowane | Nieeksportowane | Rampy prędkości są pomijane; dla ramp prędkości użyj `.fcpxml`. |
| Wymiary źródła, wybór strumienia i obrót mediów | Obsługiwane | Obsługiwane | Wybór strumienia jest przenoszony w obu kierunkach; obrót EXIF/kontenera jest odczytywany przy imporcie. |
| Pliki proxy | Przybliżone | Nieeksportowane | Import zawsze używa oryginalnej ścieżki pliku i pomija pliki proxy. |
| Jednolity kolor | Obsługiwane | Obsługiwane | Przenoszony przez producenta `color` w MLT wraz z kanałem alfa. |
| Pasy kolorów | Przybliżone | Przybliżone | Mapowane między `frei0r.test_pat_B` a Wzorcem testowym Shrimply. |
| Biały szum | Przybliżone | Przybliżone | Mapowane między MLT `noise` a generatorem Białego szumu Shrimply. |
| Licznik wraz z sygnałem dźwiękowym | Przybliżone | Nieeksportowane | Importowany jako animowany tekst oraz jednoklatkowe klipy sinusoidalne 1 kHz. |
| Klipy tytułów (`kdenlivetitle`) | Nieimportowane | Przybliżone | Eksport zapisuje klipy tekstowe Shrimply jako XML `kdenlivetitle` (`QGraphicsTextItem`) z czcionką, rozmiarem, kolorem, pogrubieniem/kursywą i wyrównaniem. |
| Sekwencje obrazów, pokazy slajdów i zastępniki brakujących mediów | Nieimportowane | Nieeksportowane | Ścieżki brakujących mediów są zachowywane do ponownego połączenia przy imporcie. |

Klipy pasów kolorów, białego szumu i licznika w projektach Kdenlive są
zazwyczaj zapisywane w osobnych plikach `.mlt` obok projektu; pliki te muszą
być czytelne podczas importu.

## Efekty wideo

Podczas importu wczytywane są wyłącznie włączone efekty na klipie na osi czasu
(efekty na klipie w koszu, na ścieżce lub na sekwencji są pomijane).

| Efekt Kdenlive | Import | Eksport | Uwagi |
| --- | --- | --- | --- |
| Przekształcenie (`qtblend`) | Przybliżone | Przybliżone | Pozycja, skala, obrót, krycie oraz klatki kluczowe są przenoszone w obu kierunkach (włącznie ze skalą niejednorodną). Ułożone w stos przekształcenia są łączone przy imporcie. |
| Tryby mieszania (`qtblend`) | Obsługiwane | Obsługiwane | Normal, Add, Multiply, Screen, Overlay, Darken, Lighten, Color Dodge, Color Burn, Hard Light, Soft Light, Difference i Exclusion są mapowane natywnie. Nierozpoznane tryby stają się trybem Normal. |
| Przycięcie (`qtcrop`) | Przybliżone | Przybliżone | Animowane przycięcie prostokątne jest przenoszone w obu kierunkach. Zaokrąglone, kołowe lub kolorowe dopełnienie staje się zwykłym prostokątem przy imporcie. |
| Rozmycie gaussowskie, pudełkowe i kierunkowe | Przybliżone | Przybliżone | `avfilter.gblur` zachowuje płaszczyzny RGB/Alfa/RGBA i klatki kluczowe; `avfilter.dblur` zachowuje promień i kąt; rozmycie pudełkowe jest przybliżane rozmyciem gaussowskim przy imporcie. |
| Kluczowanie kolorem i luminancją | Przybliżone | Przybliżone | `chroma` (kolor kluczowania, podobieństwo) oraz `frei0r.lumakey` (próg, miękkość, odwrócenie) są przenoszone z klatkami kluczowymi. |
| Lift / gamma / gain i balans bieli | Obsługiwane | Obsługiwane | Osobne dla kanałów RGB `lift_gamma_gain` oraz temperatura w kelwinach `frei0r.colgate` są mapowane z i do Gradacji kolorów (Color Grading) Shrimply wraz z klatkami kluczowymi. |
| Nasycenie, przesunięcie barwy, jasność, kontrast i `avfilter.eq` | Obsługiwane | Obsługiwane | Mapowane z i do Korekcji kolorów (Color Correction) z klatkami kluczowymi (`avfilter.eq`, `frei0r.hueshift0r`, `brightness`). |
| LUT 3D (`avfilter.lut3d`) | Obsługiwane | Obsługiwane | Bezpośrednio przenosi ścieżkę pliku LUT. |
| Odwrócenie, odbicie / przerzucenie, pikselizacja, winieta, wyostrzenie, duoton, posteryzacja, próg, poświata, płaskorzeźba, wykrywanie krawędzi, kalejdoskop, zniekształcenie obiektywu, aberacja chromatyczna, glitch, szum / ziarno, dithering | Przybliżone | Przybliżone | Mapowane z i do pasujących efektów MLT/`frei0r`/`avfilter` z animowanymi parametrami tam, gdzie są obsługiwane. |
| Zanikanie z czerni lub do czerni | Obsługiwane | Obsługiwane | Mapowane z i do rozjaśnienia oraz ściemnienia klipu (`fade_from_black`, `fade_to_black`). |
| Selektywna korekcja kolorów, rozmycie promieniowe/zoom, cień i inne efekty wideo | Nieimportowane | Nieeksportowane | Pomijane. |

## Maski efektów

| Maska Kdenlive | Import | Export | Uwagi |
| --- | --- | --- | --- |
| Prostokątne i eliptyczne kształty alfa (`mask_start-frei0r.alphaspot`) | Przybliżone | Przybliżone | Przenosi pozycję, rozmiar, obrót, wtapianie, odwrócenie oraz klatki kluczowe dla wszystkich obsługiwanych rastrowych modyfikatorów wideo wymienionych powyżej. |
| Inne kształty masek, tryby, zagnieżdżone grupy lub grupy z nieobsługiwanymi efektami | Nieimportowane | Nieeksportowane | Pomijane. |

## Efekty dźwiękowe

| Funkcja dźwięku Kdenlive | Import | Eksport | Uwagi |
| --- | --- | --- | --- |
| Narastanie i wyciszanie dźwięku klipu | Obsługiwane | Obsługiwane | Mapowane z i do płynnego narastania i wyciszania dźwięku klipu (`fadein`, `fadeout`). |
| Stałe wzmocnienie i animowana głośność | Obsługiwane | Obsługiwane | Mapowane z i do decybelowego modyfikatora wzmocnienia Gain (`volume`) z klatkami kluczowymi. |
| Głośność / wzmocnienie ścieżki | Przybliżone | Obsługiwane | Stałe wzmocnienie ścieżki jest mapowane z i do `<filter mlt_service="volume">` ścieżki. |
| Panorama / balans, filtr dolnoprzepustowy / górnoprzepustowy, zmiana wysokości dźwięku, 3-pasmowy korektor, kompresor, limiter, bramka szumów, echo, chorus, tremolo, normalizacja głośności (loudness) | Przybliżone | Przybliżone | Mapowane z i do `panner`, `avfilter.lowpass`, `avfilter.highpass`, `rbpitch`, `ladspa.1197`, `avfilter.acompressor`, `avfilter.alimiter`, `avfilter.agate`, `avfilter.aecho`, `avfilter.chorus`, `avfilter.tremolo` i `loudness` z klatkami kluczowymi. |
| Pogłos, przesterowanie i każdy inny efekt dźwiękowy | Nieimportowane | Nieeksportowane | Pomijane. |

## Napisy

| Funkcja napisów Kdenlive | Import | Eksport | Uwagi |
| --- | --- | --- | --- |
| Napisy na aktywnej sekwencji (ASS) | Przybliżone | Nieeksportowane | Przy imporcie przenoszone są czasy, tekst, podziały wierszy i twarde spacje z domyślnym wyśrodkowanym stylem na dole; ukryte ścieżki pozostają wyłączone. Aby wyeksportować, zapisz samodzielne napisy ASS przez [Eksport](../export.md#captions-and-plain-text). |
| Napisy w zagnieżdżonych sekwencjach oraz inne formaty napisów | Nieimportowane | Nieeksportowane | Pomijane. |

## Kiedy import się zatrzymuje

Import nic nie zapisuje, jeśli struktura projektu jest nieprawidłowa albo jeśli obsługiwany efekt lub wymagany przez niego dołączony plik są uszkodzone. Dotyczy to uszkodzonego pliku projektu, braku liczby klatek na sekundę lub osi czasu, błędnych wartości w obsługiwanym efekcie oraz nieczytelnego pliku PDF, obrazu warstwowego, pliku napisów lub pliku generatora.
