# Final Cut Pro

Shrimply importuje i eksportuje pliki Final Cut Pro XML (`.fcpxml`), a także
otwiera pakiety `.fcpxmld` (wybierz plik `Info.fcpxml` wewnątrz pakietu, jeśli
okno wyboru plików otwiera go jako folder). W programie Final Cut Pro aktywuj oś
czasu i wybierz **Plik → Eksportuj XML**. Informacje o starszym formacie Final
Cut Pro 7 XML (`.xml`, element główny `xmeml`) znajdziesz na stronie
[Adobe Premiere Pro](premiere.md). Zobacz
[Wymiana osi czasu](../interchange.md#media-handling), aby uzyskać informacje o
obsłudze ścieżek mediów oraz plików MKV i WebM.

Przenoszone są wyłącznie wiersze oznaczone jako **Obsługiwane** i
**Przybliżone**; wszystko inne jest pomijane.

| Funkcja Final Cut Pro | Import | Eksport | Uwagi |
| --- | --- | --- | --- |
| Wybór projektu | Przybliżone | Obsługiwane | Import odczytuje pierwszą oś czasu projektu; eksport zapisuje aktywną oś czasu Shrimply. |
| Nazwa projektu, rozmiar płótna i klatki na sekundę | Obsługiwane | Obsługiwane | Dowolna wymierna liczba klatek na sekundę jest obsługiwana w obu kierunkach. |
| Wątki (storylines), podpięte klipy, tory i przerwy | Obsługiwane | Obsługiwane | Główny i podrzędne wątki, podpięte tory i przerwy są wyrównywane do siatki klatek. |
| Klipy wideo, obrazy nieruchome i klipy dźwiękowe | Obsługiwane | Obsługiwane | Klipy oparte na plikach zachowują przycięcia, rozdzielone edycje, wybór strumienia (`srcID`), stan włączenia oraz lokalne ścieżki mediów. Podczas importu używane są pliki proxy jako rozwiązanie awaryjne, gdy brak oryginalnych mediów. |
| Klipy złożone, zsynchronizowane, wielokamerowe (multicam) i przesłuchania (auditions) | Przybliżone | Przybliżone | Podczas importu klipy złożone/zsynchronizowane są spłaszczane, klipy wielokamerowe używają wybranego ujęcia, a przesłuchania — aktywnego klipu. Podczas eksportu zwinięte sekwencje stają się złożonymi elementami `<ref-clip>` w `<media>`. |
| Dopasowanie przestrzenne, transformacja i przycinanie | Przybliżone | Przybliżone | Skala, pozycja, punkt zakotwiczenia, obrót oraz przycinanie/kadrowanie (`adjust-crop`) są przenoszone wraz z krzywymi `<keyframeAnimation>` w obu kierunkach. |
| Krycie i tryby mieszania | Obsługiwane | Obsługiwane | Statyczne i kluczowane krycie (`adjust-blend`) oraz wszystkie standardowe tryby mieszania są przenoszone w obu kierunkach. |
| Zmiana czasu trwania (`timeMap`, `conform-rate`) | Przybliżone | Przybliżone | Stała prędkość, odtwarzanie wstecz i stopklatka są przenoszone natywnie; zmienne rampy prędkości są konwertowane na schodkowe klatki kluczowe prędkości podczas importu oraz próbkowane punkty `<timeMap>` podczas eksportu. |
| Przejścia (`<transition>`) | Przybliżone | Przybliżone | Przejścia cięć oraz zanikania na krawędziach wideo są przenoszone w wątkach (`<spine>`); rozpoznane rodzaje przejść są mapowane po nazwie. |
| Głośność dźwięku, zanikania i panorama | Przybliżone | Przybliżone | Statyczna i kluczowana głośność w dB (`adjust-volume`), `fadeIn`/`fadeOut` oraz statyczna/kluczowana panorama `adjust-panner` są przenoszone w obu kierunkach. |
| Popularne filtry wideo i dźwiękowe | Przybliżone | Przybliżone | Rozpoznane modyfikatory (rozmycie, wyostrzenie, winieta, odwrócenie, poświata, kluczowanie kolorem/luminancją, korekcja/gradacja kolorów, LUT, odbicie lustrzane, pikselizacja, posteryzacja, próg, płaskorzeźba, wykrywanie krawędzi, zniekształcenie obiektywu, ziarno filmu, cień, korektor, filtr dolno-/górnoprzepustowy, wysokość dźwięku, kompresor, limiter, bramka szumów, echo, chorus, tremolo, pogłos, przesterowanie, głośność loudness) są przenoszone jako efekty `<filter-video>` / `<filter-audio>` z parametrami w klatkach kluczowych. Nierozpoznane efekty i szablony Motion są pomijane. |
| Generatory jednolitego koloru, pasów i szumu | Przybliżone | Przybliżone | Jednolity kolor, Pasy kolorów SMPTE / Wzorzec testowy oraz Biały szum są przenoszone jako klipy generatorów `<video>`. |
| Tytuły | Przybliżone | Przybliżone | Edytowalny tekst, rodzina czcionek, rozmiar, kolor, pogrubienie/kursywa, wyrównanie oraz korekty wizualne są przenoszone przez `<title>`. |
| Napisy | Przybliżone | Przybliżone | Ścieżki napisów są przenoszone jako elementy `<caption>` z czasem wyświetlania, tekstem i rolą językową. |
| Znaczniki i znaczniki rozdziałów | Przybliżone | Przybliżone | Znaczniki klipów przypisują się do klipów; komentarze osi czasu są przenoszone jako elementy `<marker>` na głównym wątku (spine). |
