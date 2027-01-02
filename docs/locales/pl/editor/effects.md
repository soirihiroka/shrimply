# Modyfikatory

Modyfikatory zmieniają wygląd lub brzmienie klipu. Zaznacz klip i otwórz kartę **Efekt**
w inspektorze, aby dodać modyfikator i dostosować jego ustawienia.

## Jak łączą się modyfikatory

Każdy modyfikator działa na wyniku poprzedniego. Aby stworzyć tło
dla tytułu, użyj **Korekcja koloru**, aby wydobyć ciepłe tony zachodu słońca,
**Przycinanie**, aby wykadrować słońce, oraz **Rozmycie gaussowskie**, aby zmiękczyć detale za
tekstem.

![Ten sam zachód słońca na każdym etapie: od surowego ujęcia przez cieplejsze kolory i kwadratowe kadrowanie po delikatne rozmycie.](../img/editor-modifier-stages.svg)

Dostępne modyfikatory zależą od klipu i już zastosowanych efektów. **Wektoryzacja** zamienia obraz w ścieżki dla efektów wektorowych i [przejść](transitions.md#visual-intros-and-outros). Możesz dodawać **Rozmycie gaussowskie**, **Inwertuj** i inne efekty pikselowe bezpośrednio do tekstu i kształtów. Źródło pozostaje edytowalne. Umieszczaj efekty ścieżek, takie jak **Drżąca ścieżka**, przed pierwszym efektem pikselowym. Przeniesienie **Transformacja** przed lub za rozmycie zmienia to, czy skalujesz czysty rysunek, czy rozmyty wynik.

Użyj **Rasteryzacja**, gdy chcesz wybrać siatkę próbkowania. Działa również na obrazach i wideo. Ustaw obie wartości **Rozmiar** niezależnie. Na przykład na płótnie 1920 × 1080 siatka 320 × 270 ze skalowaniem **Najbliższy sąsiad** daje każdej próbce prostokąt 6 × 4. Użyj **Pikselizuj**, aby bezpośrednio sterować rozmiarem bloków.

**Proporcje pikseli** pokazują szerokość jednej próbki podzieloną przez jej wysokość w tym miejscu stosu. Zmiana tej wartości edytuje skalę poziomą kolejnej **Transformacja**, dodając w razie potrzeby wyśrodkowaną Transformację. Edycja tej skali lub siatki próbkowania aktualizuje proporcje. Nie jest zapisywana osobna wartość rozciągnięcia. W przypadku transformacji z pochyleniem, maską lub sterowanej wyrażeniem edytuj transformację bezpośrednio.

Aby ponownie użyć efektu, wybierz **Kopiuj** na jego karcie, a następnie **Wklej modyfikatory** na docelowym klipie. **Zamień właściwości** (<kbd>Ctrl+Shift+V</kbd> / <kbd>⌘⇧V</kbd>) zastępuje wszystkie właściwości i modyfikatory na docelowym klipie.

**Animuj lalkę Inochi2D na podstawie wideo**

1. Uruchom serwer obliczeniowy. Przechwytywanie twarzy używa PyTorch na wybranym urządzeniu i preferuje GPU CUDA, gdy jest dostępny. Aby uruchomić lokalny serwer deweloperski, wykonaj `make dev-compute-server`. Pierwsza konfiguracja pobiera i weryfikuje wagi. Obraz serwera zawiera je do użytku offline.
2. W edytorze desktopowym wybierz wideo i dodaj **Inochi2D** jako pierwszy włączony modyfikator. Wybierz **Serwer przechwytywania** przed wybraniem modelu. Domyślnie działa on na localhost. Zdalny serwer otrzymuje przeskalowane klatki JPEG z wideo, włącznie z tłem. Używaj wyłącznie serwera, któremu ufasz.
3. Wybierz plik `.inp` lub `.inx` w polu **Model**. Lalka zastępuje obraz wideo. Wyłącz modyfikator, aby ponownie zobaczyć oryginał.

Najwyraźniejsza twarz w każdej klatce steruje pasującymi parametrami głowy, oczu, brwi i ust. Konwencjonalne nazwy, takie jak `Head:: Yaw-Pitch`, `Eye:: Left:: Blink` oraz `Mouth:: Shape`, działają automatycznie. Użyj **Siła ekspresji**, aby dostosować ruch, oraz ustawiaj klatki kluczowe dla **Fizyka**, aby uwolnić lub zrestartować ruch wtórny.

Lalka ma własną transformację. Pozycja jest przesunięciem względem środka płótna. Skalowanie przerysowuje siatkę w rozdzielczości wyjściowej. Drobne detale nadal zależą od tekstur modelu.

Podgląd może pokazywać pozę spoczynkową lub ostatnią obliczoną klatkę podczas działania przechwytywania i symulacji. Edytor buforuje ruch twarzy lokalnie do ponownego użycia w różnych lalkach. Zmiana kadrowania lalki nie narusza przechwytywania ani symulacji. Eksport czeka na żądaną pozę. Jeśli pierwsze przechwytywanie się nie powiedzie, sprawdź serwer i model, a następnie wyłącz i włącz modyfikator, aby spróbować ponownie.

W [CLI](cli.md) przekaż model podczas dodawania modyfikatora. Zastąp projekt, ID klipu i ścieżkę pliku własnymi wartościami. Usuń `--dry-run`, aby zastosować zmianę.

```sh
shrimply --project shot.shrimplydb clips add-modifier --item-id "$CLIP_ID" --modifier Inochi2D --index 0 --model /path/to/avatar.inx --dry-run
```

Aby uzyskać bezpośrednią kontrolę nad poszczególnymi parametrami rigu i sterownikami fizyki, zobacz [Inochi2D w Ebi](../ebi/elements/media.md).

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

### Automatyczne ściszanie tła

Wybierz klip audio i ustaw pole **Rola** w sekcji **Odtwarzanie** (dla generatorów i klawiatur w sekcji **Wyjście**). Dla narracji wybierz **Główny**, a dla muzyki **Tło**. Podczas odtwarzania i eksportu tło cichnie o 12 dB, gdy słychać główny dźwięk. W krótkich przerwach pozostaje ściszone, a w dłuższych stopniowo wraca do poprzedniej głośności.

Muzyka z nazwą wykonawcy oraz okładką lub nazwą albumu i numerem utworu jest importowana jako tło. Nagrania, pliki oznaczone jako mowa i pliki z niewystarczającymi danymi otrzymują rolę główną. Rolę można zmienić w każdej chwili.

## Buforowanie renderu

Zamiast osobnego menu plików proxy dodaj modyfikator Pamięć podręczna (Cache) w tym miejscu stosu wizualnego
lub audio, które chcesz wstępnie wyrenderować:

- W rastrowych klipach wizualnych dodaj Cache, wybierz preset H.265 (Kompaktowy, Zrównoważony,
  Wysoki lub Bezstratny) i kliknij **Renderuj wstępnie** (lub **Renderuj ponownie** po wcześniejszych zmianach w stosie).
- W klipach audio dodaj Cache, wybierz Opus (Kompaktowy, Zrównoważony, Wysoki) lub FLAC
  Bezstratny i kliknij **Renderuj wstępnie** / **Renderuj ponownie**.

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
| Wektorowe | Transformacja, Krycie, Powtórzenie, Drżąca ścieżka, Przesunięcie ścieżki (tylko Rysunek), HSV, Maska tekstu (tylko Tekst) |
| Rastrowe: transformacja i granice | Transformacja, Kadrowanie (procenty lub piksele), Narożniki (Corner Pin), Granice tekstury, Próbkowanie, Dystorsja obiektywu, Drżenie kamery |
| Rastrowe: kolor i tonacja | Korekcja kolorów, Grading kolorów, Krzywe kolorów, Transformacja przestrzeni barw, LUT, Mikser kanałów, Duoton, Odwróć, Posteryzacja, Próg, Dithering |
| Rastrowe: rozmycie, blask i wyostrzanie | Rozmycie Gaussa, Rozmycie kierunkowe, Rozmycie promieniste, Rozmycie przybliżenia, Rozmycie bokeh, Tilt-shift, Wyostrzenie, Blask, Winieta |
| Rastrowe: oświetlenie | Flara obiektywu, Smugi anamorficzne, Gwiazdki świetlne, Halacja, Promienie światła, Przecieki światła, Przejście światła |
| Rastrowe: czas i redukcja szumów | Echo, Przemieszczenie w czasie, Odszumianie wideo |
| Rastrowe: kluczowanie, maski i pamięć podręczna | Krycie, Kluczowanie kolorem (Chroma key), Kluczowanie luminancją (Luma key), Maska, Segment Anything 2, Przezroczyste wypełnienie, Obrys alfa, Cień, Pamięć podręczna |
| Rastrowe: stylizacja i zniekształcenia | Kuwahara, Mozaika, Kropki, Półtony, CRT, Szum, Aberracja chromatyczna, Wykrywanie krawędzi, Wytłoczenie, Erozja, Rybie oko, Wir, Uwypuklenie, Fala, Lustro, Kalejdoskop, Mapa przemieszczeń, Turbulentne przemieszczenie, Glitch |
| Dźwięk | Pamięć podręczna, Wzmocnienie, Panorama, Wysokość tonu, Odszumianie (RNNoise / DeepFilterNet), 3-pasmowy korektor, Filtr, Bramka szumów, Szerokość stereo, Tremolo, Bitcrusher, Chorus, Kompresor, Limiter, Pogłos, Zbliżenie, Mikrofon telefoniczny, Echo, Przester, [Zmiana głosu](integrations/local-ai.md#speech-and-voice) |

Aby uzyskać dynamiczne zbliżenie z kolorowymi krawędziami, dodaj **Rozmycie zbliżeniowe** i zwiększ **Rozdzielenie kolorów**. Przesuń **Środek** w punkt, który ma pozostać ostry. Aby dodać odbicia ze źródła światła, umieść na nim **Flara obiektywu**. **Smugi anamorficzne** i **Rozbłysk gwiaździsty** wyłapują jasne obszary w klipie. Zwiększ **Próg**, aby odizolować najjaśniejsze światła.

W **Krzywe kolorów** wybierz kanał i przeciągaj punkty w pionie. RGB oraz poszczególne kanały kolorów mają pięć stałych poziomów wejściowych. Trzy krzywe barwy mają sześć punktów wokół koła barw. Każdy kanał zachowuje swoje zmiany po przełączeniu na inny. Animuj pojedyncze punkty lub użyj **Miks**, aby płynnie wygasić całą korekcję.

Aby sterować **Mapa przemieszczenia** za pomocą innego klipu, przeciągnij **Źródło** na ten klip na osi czasu. Czerwień steruje przemieszczeniem poziomym, a zieleń przemieszczeniem pionowym. Obszary średnioszare i przezroczyste pozostawiają obraz bez zmian. **Faza** obraca kierunek przemieszczenia. Wyczyść źródło, aby wrócić do mapy proceduralnej.

Trzy modyfikatory korzystają z wcześniejszych klatek tego samego klipu, włączając efekty powyżej nich na stosie. Na początku klipu używają tylko dostępnych klatek.

- **Echo** miesza wcześniejsze kopie klipu. Ustaw **Odstęp w klatkach**, aby określić odległość między kopiami, oraz **Spadek**, aby określić, jak szybko smuga znika.
- **Przesunięcie czasowe** przesuwa się przez wcześniejsze klatki na przestrzeni obrazu. **Kąt** steruje kierunkiem, a **Klatki** ograniczają opóźnienie.
- **Odszumianie wideo** wyrównuje do czterech wcześniejszych klatek i wygładza sąsiednie piksele w każdej klatce. Zmniejsz **Próg**, aby zachować więcej detali. Ustaw **Siła czasowa** na zero, aby używać wyłącznie filtrowania przestrzennego. Renderer desktopowy używa przepływu optycznego. Przeglądarka wyszukuje ruch w zakresie jednego piksela.

Każda dodatkowa klatka wymaga pamięci. Jeśli stos przekroczy budżet renderera, zmniejsz **Klatki** lub **Kopie** albo wyrenderuj wstępnie wcześniejsze efekty za pomocą **Pamięci podręcznej**.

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

Zaznaczenie klipu Paint (utworzonego przez **Dodaj → Dodaj klip… → Malowanie**) dodaje wektorowe
narzędzia rysowania do lewego paska panelu Podgląd:

| Narzędzie | Skrót | Działanie |
| --- | --- | --- |
| Pióro | <kbd>B</kbd> | Rysowanie pociągnięć wektorowych (<kbd>[</kbd> / <kbd>]</kbd> zmienia rozmiar pędzla; próbki wybierają teksturę pędzla). |
| Wypełnienie | <kbd>F</kbd> | Wypełnianie zamkniętych obszarów. |
| Gumka | <kbd>E</kbd> | Wymazywanie fragmentów pociągnięć. |
| Dostosuj punkty | Przytrzymaj <kbd>Ctrl</kbd> | Zmiana kształtu punktów kontrolnych istniejących pociągnięć. |
| Transformacja pociągnięcia | <kbd>T</kbd> | Przesuwanie, skalowanie lub obracanie zaznaczonych pociągnięć. |
| Kalka (Onion skin) | −1 / +1 | Nakładanie sąsiednich klatek Paint do animacji poklatkowej. |
