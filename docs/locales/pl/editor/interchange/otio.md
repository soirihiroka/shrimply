# OpenTimelineIO

Shrimply importuje i eksportuje zwykłe osie czasu `.otio` (`Timeline.1` /
`Stack.1`). Podczas importu wybierz rozmiar płótna oraz liczbę klatek na sekundę
w oknie dialogowym importu (dopasuj ustawienia oryginalnej sekwencji, aby
uzyskać najwierniejszą synchronizację czasową). Informacje o obsłudze ścieżek
mediów oraz formatów MKV i WebM znajdują się w sekcji
[Wymiana osi czasu](../interchange.md#media-handling).

Przenoszone są wyłącznie wiersze oznaczone jako **Obsługiwane** i
**Przybliżone**; wszystko inne jest pomijane.

| Funkcja OTIO | Import | Eksport | Uwagi |
| --- | --- | --- | --- |
| Nazwa projektu | Obsługiwane | Obsługiwane | Zapisywana jako nazwa osi czasu (import w razie braku używa nazwy pliku `.otio`). |
| Rozmiar płótna i klatki na sekundę | Nieimportowane | Przybliżone | Podstawowy schemat OTIO nie przechowuje rozmiaru płótna; eksport zapisuje liczbę klatek na sekundę projektu w wartościach `RationalTime.1`, a import pozwala wybrać rozmiar płótna i klatkaż. |
| Ścieżki wideo i dźwięku | Obsługiwane | Obsługiwane | Kolejność ścieżek, stan włączenia oraz metadane wzmocnienia ścieżki Shrimply są przenoszone w obu kierunkach. |
| Klipy, wyłączone klipy i przerwy (`Clip.1`, `Clip.2`, `Gap.1`, `Filler.1`) | Obsługiwane | Obsługiwane | Cięcia, przycięcia, stan wyłączenia oraz przerwy są przenoszone bez strat. Import przyciąga do wyjściowej siatki klatek i pomija klipy krótsze niż jedna klatka. |
| Przycięcia źródła i kod czasowy mediów | Obsługiwane | Obsługiwane | Używa `source_range` i `available_range`. |
| Media lokalne (`ExternalReference.1`) | Obsługiwane | Obsługiwane | Obsługuje ścieżki bezwzględne, ścieżki względne i adresy URL `file:`. Lokalne pliki offline zachowują swoje ścieżki do ponownego powiązania podczas importu. |
| Zagnieżdżone stosy i ścieżki | Przybliżone | Przybliżone | Zwinięte sekwencje są przenoszone jako zagnieżdżone węzły `Stack.1` z zastosowanymi przycięciami. |
| Przejścia (`Transition.1`) | Przybliżone | Przybliżone | Przenikania (`SMPTE_Dissolve`), nazwane przejścia (`Custom_Transition`) oraz zanikania na krawędziach są przenoszone między stykającymi się klipami lub na krawędziach klipów. |
| Stała prędkość, odtwarzanie wstecz i stopklatka (`LinearTimeWarp.1`, `FreezeFrame.1`) | Przybliżone | Obsługiwane | Stała prędkość, odtwarzanie wstecz i stopklatki są przenoszone przez standardowe efekty czasu OTIO. |
| Generatory (`GeneratorReference.1`) | Przybliżone | Przybliżone | Jednolity kolor (`kdenlive:SolidColor`), pasy SMPTE (`SMPTEBars`), biały szum (`WhiteNoise`) i tekst Shrimply (`shrimply:Text`) są przenoszone w obu kierunkach. |
| Znaczniki klipów i osi czasu (`Marker.2`) | Przybliżone | Przybliżone | Znaczniki klipów przypisują się do klipów; komentarze osi czasu są przenoszone jako znaczniki na poziomie stosu z nazwami kolorów. |
| Metadane klipów Shrimply | Przybliżone | Przybliżone | Statyczne krycie, tryb mieszania, wzmocnienie, panorama i indeks strumienia są przenoszone w obie strony przez `metadata.shrimply`. |
| Transformacja, przycinanie, klatki kluczowe, efekty wizualne/dźwiękowe i napisy | Nieimportowane | Nieeksportowane | Pomijane; dla efektów i klatek kluczowych użyj [Final Cut Pro XML](final-cut-pro.md), [Kdenlive](kdenlive.md) lub [FCP7 XML](premiere.md). |
| Pakiety OTIO (`.otioz`, `.otiod`) | Nieimportowane | Nieeksportowane | Wyłącznie zwykłe pliki `.otio` z osobnymi lokalnymi mediami. |
