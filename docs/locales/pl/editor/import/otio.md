# OpenTimelineIO

Otwórz zwykłą oś czasu `.otio` (`Timeline.1` / `Stack.1`) i wybierz rozmiar płótna oraz liczbę klatek na sekundę w oknie dialogowym importu. Dopasuj ustawienia oryginalnej sekwencji, aby uzyskać najwierniejszą synchronizację czasową. Informacje o obsłudze formatów MKV i WebM znajdują się w sekcji [Import](../import.md#media-handling-on-import).

Konwertowane są wyłącznie poniższe wiersze oznaczone jako **Obsługiwane** i **Przybliżone**; wszystko inne jest pomijane.

| Funkcja OTIO | Status | Co otrzymujesz |
| --- | --- | --- |
| Nazwa projektu | Obsługiwane | Pobierana z nazwy osi czasu, a w razie jej braku — z nazwy pliku `.otio`. |
| Rozmiar płótna i klatki na sekundę | Nieimportowane | Wybierane w oknie dialogowym importu (podstawowy schemat OTIO ich nie przechowuje). |
| Ścieżki wideo i dźwięku | Obsługiwane | Kolejność ścieżek i stan włączenia są zachowywane. Nieobsługiwane rodzaje ścieżek są pomijane. |
| Klipy i przerwy (`Clip.1`, `Clip.2`, `Gap.1`, `Filler.1`) | Obsługiwane | Pozycje cięć kumulują czasy źródłowe i są zaokrąglane do wyjściowej siatki klatek. Klipy krótsze niż jedna klatka są pomijane; końcowa przerwa może nie wydłużać osi czasu. |
| Przycięcia źródła i kod czasowy mediów | Obsługiwane | Używa `source_range` lub `available_range` w razie jego pominięcia, odejmując początkowy kod czasowy z `available_range`. |
| Media lokalne (`ExternalReference.1`) | Obsługiwane | Obsługuje ścieżki bezwzględne, ścieżki względne względem pliku `.otio` oraz adresy URL `file:`. Gdy istnieje wiele odwołań do mediów, używane jest aktywne odwołanie. Lokalne pliki offline zachowują swoje ścieżki do ponownego powiązania. |
| Zagnieżdżone stosy i ścieżki | Przybliżone | Stają się edytowalnymi zwiniętymi sekwencjami z zastosowanymi przycięciami. Odtwarzany jest wyłącznie rodzaj mediów pasujący do ścieżki nadrzędnej. |
| Przenikania SMPTE (`Transition.1`) | Przybliżone | Stają się wyśrodkowanymi przenikaniami między stykającymi się klipami albo przejściami wejścia/wyjścia na krawędziach klipów. Asymetryczne przesunięcia są przybliżane, a czasy trwania mogą zostać ograniczone do sąsiednich klipów. |
| Odtwarzanie ze stałą prędkością (`LinearTimeWarp.1`) | Przybliżone | Włączone niezerowe liniowe zniekształcenia czasu na klipach opartych na plikach zmieniają prędkość odtwarzania przy zachowaniu długości montażowej. Jeśli na jednym klipie występuje ich wiele, stosuje się tylko ostatnie. |
| Jednolity kolor Kdenlive (`GeneratorReference.1`) | Obsługiwane | `kdenlive:SolidColor` na ścieżce wideo staje się jednolitym tłem Shrimply. |
| Wyłączone klipy | Nieimportowane | Zachowywane jako przerwy. |
| Brakujące media, zdalne adresy URL, sekwencje obrazów i inne generatory | Nieimportowane | Zachowywane jako przerwy. |
| Stopklatki (prędkość zerowa), rampy prędkości i inne efekty | Nieimportowane | Pomijane. |
| Przejścia inne niż przenikania | Nieimportowane | Stają się prostymi cięciami. |
| Znaczniki i początkowy kod czasowy osi czasu | Nieimportowane | Pomijane. |
| Pakiety OTIO (`.otioz`, `.otiod`) | Nieimportowane | Nieobsługiwane; wyeksportuj zwykłą oś czasu `.otio` z osobnymi plikami mediów. |
