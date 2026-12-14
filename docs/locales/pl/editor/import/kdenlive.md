# Kdenlive

Otwarcie pliku `.kdenlive` konwertuje aktywną oś czasu na nowy projekt Shrimply. Jest to konwersja jednokierunkowa. Import używa oryginalnych ścieżek do mediów i pomija pliki proxy. Informacje o obsłudze formatów MKV i WebM znajdują się w sekcji [Import](../import.md#media-handling-on-import).

Konwertowane są wyłącznie poniższe wiersze oznaczone jako **Obsługiwane** i **Przybliżone**; wszystko inne jest pomijane.

## Projekt i oś czasu

| Funkcja Kdenlive | Status | Co otrzymujesz |
| --- | --- | --- |
| Klatki na sekundę i rozmiar płótna | Obsługiwane | Pobierane z profilu projektu. |
| Proporcje pikseli, tryb skanowania, metadane koloru, nazwa profilu i ustawienia dźwięku | Nieimportowane | Shrimply zachowuje własne wartości domyślne. |
| Nazwa projektu | Przybliżone | Nazwa pliku `.kdenlive`. Tytuł projektu z Kdenlive jest pomijany. |
| Kolejność ścieżek wideo i dźwięku | Obsługiwane | Czarne ścieżki i ścieżki podglądu osi czasu są odrzucane. |
| Stan włączenia ścieżki | Obsługiwane | Ustawienie ukrywania w Kdenlive (dźwięk, wideo lub oba) staje się stanem włączenia/wyłączenia ścieżki. |
| Nazwy ścieżek, blokady, wysokość, zwinięcie, wybór ścieżki docelowej i efekty ścieżki | Nieimportowane | Odrzucane. |
| Przerwy, pozycje klipów, przycięcia początku/końca i czasy trwania źródeł | Obsługiwane | Pozycje, przerwy i przycięcia są dopasowywane do liczby klatek na sekundę projektu. |
| Oba pasy jednej ścieżki Kdenlive | Przybliżone | Każdy niepusty pas staje się osobną ścieżką. Miksy między pasami są odrzucane. |
| Zagnieżdżone sekwencje | Przybliżone | Sekwencje użyte na osi czasu stają się zwiniętymi sekwencjami. Nieużywane sekwencje w koszu oraz napisy wewnątrz zagnieżdżonych sekwencji są pomijane. |
| Miksy, przenikania, wycierania i kompozycje | Nieimportowane | Odrzucane. |
| Znaczniki osi czasu i znaczniki klipów | Przybliżone | Stają się komentarzami wraz z ich tekstem. Długość zakresu jest zachowywana. Znaczniki punktowe stają się komentarzami jednoklatkowymi. Znaczniki klipów podążają za przycięciami i prędkością danej kopii, w tym odtwarzaniem wstecz. Znaczniki wewnątrz zagnieżdżonej sekwencji pojawiają się na aktywnej osi czasu. Nakładające się komentarze trafiają na osobne ścieżki. Klip zawierający zarówno dźwięk, jak i wideo tworzy jeden komentarz. Kolory kategorii używają palety Shrimply. Komentarze nie przesuwają się, jeśli później zmodyfikujesz klip źródłowy. |
| Grupy klipów, strefy, notatki, foldery kosza, miniatury i nieużywane klipy w koszu | Nieimportowane | Odrzucane. |
| Prowadnice podglądu i stan interfejsu edytora | Nieimportowane | Odrzucane. |

## Media i generatory

| Źródło Kdenlive | Status | Co otrzymujesz |
| --- | --- | --- |
| Pliki wideo i dźwiękowe | Obsługiwane | Importowane z wybranym strumieniem wideo lub dźwięku. Odtwarzanie nadal zależy od obsługi mediów w Shrimply. |
| JPEG, PNG, WebP, BMP, TIFF, GIF, SVG i PDF | Obsługiwane | Importowane jako obrazy. W przypadku pliku PDF używana jest pierwsza strona. |
| Obrazy warstwowe Krita i PSD | Obsługiwane | Warstwy są importowane. Skalowanie używa metody najbliższego sąsiada. |
| Stała prędkość, odtwarzanie wstecz i zachowanie wysokości dźwięku | Obsługiwane | Prędkość, odtwarzanie wstecz i blokada wysokości dźwięku są przenoszone, włącznie z odwróconymi przycięciami. |
| Zmienna prędkość (mapowanie czasu) | Nieimportowane | Rampy prędkości są pomijane. |
| Wymiary źródła, wybór strumienia i obrót mediów | Obsługiwane | Importowane, jeśli są zapisane w pliku. |
| Pliki proxy | Przybliżone | Używany jest oryginalny plik. Plik proxy jest pomijany. |
| Jednolity kolor | Obsługiwane | Importowany jako jednolite tło, z uwzględnieniem przezroczystości. |
| Pasy kolorów | Przybliżone | Importowane jako statyczny wzorzec testowy Shrimply. Style pasów w Kdenlive nie pasują, więc wybrany styl jest odrzucany. |
| Biały szum | Przybliżone | Importowany jako wideo i dźwięk białego szumu Shrimply. Wzorzec szumu i obraz stereo nie są odwzorowywane, a przycięty początek może być przesunięty. |
| Licznik wraz z sygnałem dźwiękowym | Przybliżone | Kierunek, styl tekstu, liczenie z pomijaniem klatek (drop-frame), przycięcia oraz szare tło stają się animowanym tekstem. Sygnały dźwiękowe stają się osobnymi jednoklatkowymi klipami sinusoidalnymi 1 kHz. Krój pisma może się różnić. Pierścienie, celownik i wskazówka na tle zegara są pomijane. |
| Inne generatory i listy odtwarzania | Nieimportowane | Pozostawiane jako ścieżki mediów, których Shrimply może nie odtworzyć. |
| Klipy napisów tytułowych i szablony tytułów | Nieimportowane | Pomijane. |
| Sekwencje obrazów i pokazy slajdów | Nieimportowane | Czasy trwania pokazu slajdów są pomijane. |
| Zastępniki brakujących mediów | Nieimportowane | Pozostają brakujące. Shrimply zachowuje zapisaną ścieżkę. |

Klipy pasów kolorów, białego szumu i licznika są zazwyczaj zapisywane w osobnych plikach `.mlt` obok projektu. Pliki te muszą być czytelne podczas importu. Po konwersji element w Shrimply nie potrzebuje już pliku generatora.

## Efekty wideo

Importowane są wyłącznie włączone efekty na klipie na osi czasu. Efekty na klipie w koszu, na ścieżce lub na sekwencji są pomijane.

| Efekt Kdenlive | Status | Co otrzymujesz |
| --- | --- | --- |
| Przekształcenie (Transform) | Przybliżone | Pozycja, skala, obrót, punkt zakotwiczenia, krycie oraz ich klatki kluczowe są przenoszone, włącznie ze skalą niejednorodną. Ułożone w stos przekształcenia są łączone. Ścinanie (shear) oraz przycinanie w środku stosu mogą być niedokładne. |
| Tryby mieszania Zwykły (Normal) i Ekran (Screen) | Obsługiwane | Inne tryby mieszania stają się trybem Zwykły. |
| Przycięcie (Crop) | Przybliżone | Animowane przycięcie prostokątne jest przenoszone. Zaokrąglone, kołowe lub kolorowe dopełnienie staje się zwykłym prostokątem. Przycięcie po obrocie może podążać za nieobróconym źródłem. |
| Rozmycie gaussowskie | Przybliżone | Rozmycie wyłącznie koloru lub wyłącznie kanału alfa jest zachowywane. Każdy inny wybór kanałów rozmywa cały obraz. |
| Kluczowanie kolorem (Chroma key) | Przybliżone | Kolor kluczowania i wariancja (mapowana na podobieństwo w Shrimply, włącznie z animacją) są przenoszone. Animowany kolor kluczowania staje się jednym kolorem. Pozostałe ustawienia kluczowania używają wartości domyślnych Shrimply. |
| Nasycenie | Obsługiwane | Importowane jako korekcja kolorów, włącznie z animacją. |
| Przesunięcie barwy | Obsługiwane | Importowane jako korekcja kolorów, włącznie z animacją. |
| Lift / gamma / gain | Przybliżone | Kanał czerwony staje się jasnością, gammą i wartością. Różnice między kanałami są odrzucane. |
| Zanikanie z czerni lub do czerni | Obsługiwane | Importowane jako rozjaśnienie lub ściemnienie klipu. |
| Selektywna korekcja kolorów | Nieimportowane | Odrzucane. |
| Każdy inny efekt wideo | Nieimportowane | Odrzucane. |

## Maski efektów

| Maska Kdenlive | Status | Co otrzymujesz |
| --- | --- | --- |
| Prostokątne i eliptyczne kształty alfa (Alpha Shapes) | Przybliżone | Obejmuje efekty Przycięcie, Rozmycie gaussowskie, Kluczowanie kolorem, Nasycenie, Przesunięcie barwy oraz Lift / Gamma / Gain. Maska jest stosowana do każdego modyfikatora w grupie. |
| Inne kształty masek, tryby, zagnieżdżone grupy lub grupy z innymi efektami | Nieimportowane | Maska i zgrupowane efekty są pomijane. |

## Efekty dźwiękowe

| Funkcja dźwięku Kdenlive | Status | Co otrzymujesz |
| --- | --- | --- |
| Narastanie i wyciszanie dźwięku klipu | Obsługiwane | Importowane jako płynne narastanie i wyciszanie dźwięku. |
| Stałe wzmocnienie | Obsługiwane | Importowane jako decybelowy modyfikator wzmocnienia (Gain). |
| Animowana głośność | Obsługiwane | Klatki kluczowe poziomu stają się modyfikatorem wzmocnienia (Gain). |
| Każdy inny efekt dźwiękowy | Nieimportowane | Odrzucane. |
| Efekty dźwiękowe ścieżki i miksowanie | Nieimportowane | Pomijane. Importowane są wyłącznie efekty na klipie. |

## Napisy

| Funkcja napisów Kdenlive | Status | Co otrzymujesz |
| --- | --- | --- |
| Napisy na aktywnej sekwencji (ASS) | Przybliżone | Czasy, tekst, podziały wierszy i twarde spacje są przenoszone. |
| Ukryte napisy | Obsługiwane | Ukryta ścieżka napisów pozostaje wyłączona. |
| Czcionki, obrysy, pozycja i inne style | Przybliżone | Zastępowane jednym wyśrodkowanym napisem na dole. |
| Napisy w zagnieżdżonych sekwencjach oraz inne formaty napisów | Nieimportowane | Pomijane. |

## Kiedy import się zatrzymuje

Import nic nie zapisuje, jeśli struktura projektu jest nieprawidłowa albo jeśli obsługiwany efekt lub wymagany przez niego dołączony plik są uszkodzone. Dotyczy to uszkodzonego pliku projektu, braku liczby klatek na sekundę lub osi czasu, błędnych wartości w obsługiwanym efekcie oraz nieczytelnego pliku PDF, obrazu warstwowego, pliku napisów lub pliku generatora.

Brakujące źródła MKV i WebM zatrzymują import. Inne brakujące media mogą pozostać w trybie offline podczas importu i będą wyświetlane jako brakujące podczas odtwarzania.
