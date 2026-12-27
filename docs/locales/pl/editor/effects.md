# Modyfikatory

Modyfikatory zmieniają wygląd lub brzmienie klipu. Zaznacz klip i otwórz kartę **Efekt**
w inspektorze, aby dodać modyfikator i dostosować jego ustawienia.

## Jak łączą się modyfikatory

Każdy modyfikator działa na wyniku poprzedniego. Aby stworzyć tło
dla tytułu, użyj **Korekcji kolorów**, aby wydobyć ciepłe tony zachodu słońca,
**Kadrowania**, aby wykadrować słońce, oraz **Rozmycia Gaussa**, aby zmiękczyć detale za
tekstem.

![Ten sam zachód słońca na każdym etapie: od surowego ujęcia przez cieplejsze kolory i kwadratowe kadrowanie po delikatne rozmycie.](../img/editor-modifier-stages.svg)

Dostępne modyfikatory zależą od rodzaju klipu oraz wcześniej zastosowanych efektów.
**Wektoryzuj** zamienia obraz w ścieżki dla efektów wektorowych i
[przejść](transitions.md#visual-intros-and-outros). **Rasteryzuj** zamienia
treści takie jak kształty czy sceny 3D w piksele dla efektów takich jak rozmycie.

Aby ponownie użyć efektu, wybierz **Kopiuj** na jego karcie, a następnie **Wklej modyfikatory** na
klipie docelowym. **Zastąp właściwości** (<kbd>Ctrl+Shift+V</kbd> / <kbd>⌘⇧V</kbd>)
zastępuje wszystkie właściwości i modyfikatory klipu docelowego.

## Wbudowane karty klipu

Nad stosem modyfikatorów klipy wizualne udostępniają stałe karty:

- Odtwarzanie steruje prędkością (dokładne ułamki; wartości ujemne odtwarzają wstecz),
  ograniczeniem liczby klatek na sekundę (Natywne lub własna wartość stosowana jednocześnie do obrazu i
  klatek kluczowych) oraz trybem powtarzania (Powtarzaj, Ping-pong, Zatrzymaj lub Puste).
- Stabilizacja oferuje stabilizację kamery L1 oraz MeshFlow (wyłączoną, gdy aktywny jest
  strumień wideo z maską alfa).
- Kompozycja steruje widocznością, nadpróbkowaniem, kryciem, trybem mieszania oraz
  maską alfa na poziomie karty.
- Transformacja i Rozmycie ruchu ustawiają położenie, skalę, obrót, punkt zakotwiczenia oraz
  kąt migawki, fazę i liczbę próbek.

Importowane klipy audio startują z modyfikatorem Wzmocnienie ustawionym na 0 dB, chyba że
[zaimportowany projekt](interchange.md) określa inny poziom. Możesz go przestawiać, wyłączać
lub usuwać tak jak każdy inny modyfikator.

## Buforowanie renderu

Zamiast osobnego menu plików proxy dodaj modyfikator Pamięć podręczna (Cache) w tym miejscu stosu wizualnego
lub audio, które chcesz wstępnie wyrenderować:

- W rastrowych klipach wizualnych dodaj Cache, wybierz preset H.265 (Kompaktowy, Zrównoważony,
  Wysoki lub Bezstratny) i kliknij **Wypal** (lub **Wypal ponownie** po wcześniejszych zmianach w stosie).
- W klipach audio dodaj Cache, wybierz Opus (Kompaktowy, Zrównoważony, Wysoki) lub FLAC
  Bezstratny i kliknij **Wypal** / **Wypal ponownie**.

## Trzy sposoby maskowania

| Podejście | Konfiguracja | Typowe zastosowanie |
| --- | --- | --- |
| Maska w nagłówku karty | Kliknij ikonę Maski w nagłówku Kompozycji (dla wyjścia rastrowego) lub dowolnej karty modyfikatora rastrowego innej niż Cache. | Ograniczenie krycia lub pojedynczego efektu (np. rozmycia lub korekcji barwnej) do Prostokąta, Elipsy lub Wielokąta narysowanego na płótnie z regulacją wtapiania, zaokrąglenia i odwrócenia. |
| Modyfikator Maska między klipami | Dodaj rastrowy modyfikator Maska, a następnie przeciągnij jego przycisk **Źródło** z inspektora na inny klip wizualny na osi czasu. | Użycie animowanego tekstu, kształtów, wideo lub sceny Ebi na innej ścieżce jako maski alfa lub luminancji na żywo. |
| Segment Anything 2 | Dodaj Segment Anything 2 (lub Przezroczyste wypełnienie), ustaw punkty pierwszego planu/tła albo ramkę na podglądzie i kliknij **Analizuj**. | Śledzenie i izolowanie poruszających się obiektów między klatkami wideo za pośrednictwem [Serwera wnioskowania](../servers/compute-server.md). |

## Katalog modyfikatorów

| Etap lub ścieżka | Modyfikatory |
| --- | --- |
| Scena 3D (`.obj`) | Podłoże, Światło punktowe, Słońce, Obiekt 3D, Kształt 3D, Tekst 3D |
| Wektor | Transformacja, Krycie, Powtarzanie, Drżąca ścieżka, Przesunięcie ścieżki (tylko Paint), HSV, Maska tekstu (tylko Tekst) |
| Raster: transformacja i granice | Transformacja, Kadrowanie (procenty lub piksele), Przypięcie narożników, Granice tekstury, Próbkowanie, Zniekształcenie obiektywu |
| Raster: kolor i ton | Korekcja kolorów, Korekcja barwna (grading), Mikser kanałów, Duoton, Odwróć, Posteryzacja, Próg, Dithering |
| Raster: rozmycie, poświata i wyostrzenie | Rozmycie Gaussa, Rozmycie kierunkowe, Rozmycie promieniste, Rozmycie zoom, Wyostrzenie, Poświata, Winieta |
| Raster: kluczowanie, maski i buforowanie | Krycie, Kluczowanie kolorem, Kluczowanie luminancją, Maska, Segment Anything 2, Przezroczyste wypełnienie, Obrys alfa, Cień, Cache |
| Raster: stylizacja i zniekształcenia | Kuwahara, Mozaika, Półtony, CRT, Szum, Aberracja chromatyczna, Wykrywanie krawędzi, Wytłoczenie, Erozja, Rybie oko, Wir, Wybrzuszenie, Fala, Lustro, Kalejdoskop, Mapa przemieszczeń |
| Dźwięk | Cache, Wzmocnienie, Panorama, Wysokość tonu, Odszumianie (RNNoise / DeepFilterNet), 3-pasmowy EQ, Filtr, Bramka szumów, Szerokość stereo, Tremolo, Bitcrusher, Chorus, Kompresor, Limiter, Pogłos, Zbliżenie, Mikrofon telefoniczny, Echo, Przesterowanie, [Zmiana głosu](integrations/local-ai.md#speech-and-voice) |

## Klatki kluczowe, krzywe i wyrażenia

Animowalne właściwości w inspektorze mają przełączniki Klatki kluczowe i Wyrażenie:

- Wykres klatek kluczowych edytuje wartości skalarne w trybie RawValue, prędkość przestrzenną lub koloru
  w trybie Speed oraz wybory dyskretne w trybie Step, oferując 73 presety łagodzenia
  (domyślnie Manim Smooth) oraz kopiowanie i wklejanie klatek kluczowych skrótami <kbd>Ctrl+C</kbd> / <kbd>Ctrl+V</kbd>
  (<kbd>⌘C</kbd> / <kbd>⌘V</kbd>).
- Przełącznik kodu obok właściwości oblicza [wyrażenie Ebi](../ebi/expressions.md)
  na podstawie bieżącego `value` właściwości (np. `value + sin(t * 4) * 20`) i
  może przekazywać sygnały między klipami w sekcji Sygnały.

## Klipy i narzędzia Paint

Zaznaczenie klipu Paint (utworzonego przez **Dodaj → Dodaj klip… → Paint**) dodaje wektorowe
narzędzia rysowania do lewego paska panelu Podgląd:

| Narzędzie | Skrót | Działanie |
| --- | --- | --- |
| Pióro | <kbd>B</kbd> | Rysowanie pociągnięć wektorowych (<kbd>[</kbd> / <kbd>]</kbd> zmienia rozmiar pędzla; próbki wybierają teksturę pędzla). |
| Wypełnienie | <kbd>F</kbd> | Wypełnianie zamkniętych obszarów. |
| Gumka | <kbd>E</kbd> | Wymazywanie fragmentów pociągnięć. |
| Dostosuj punkty | Przytrzymaj <kbd>Ctrl</kbd> | Zmiana kształtu punktów kontrolnych istniejących pociągnięć. |
| Transformacja pociągnięcia | <kbd>T</kbd> | Przesuwanie, skalowanie lub obracanie zaznaczonych pociągnięć. |
| Kalka (Onion skin) | −1 / +1 | Nakładanie sąsiednich klatek Paint do animacji poklatkowej. |
