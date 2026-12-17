# Adobe Premiere Pro

Otwórz projekt Premiere Pro (`.prproj`) lub starszy eksport Final Cut Pro 7 XML
(`.xml`, element główny `xmeml`). Aby wyeksportować XML, zaznacz sekwencję
w Premiere Pro i wybierz **Plik → Eksport → Final Cut Pro XML** (zobacz
[przewodnik Adobe po eksporcie XML](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html)).
Starsze eksporty `xmeml` z innych edytorów, w tym z DaVinci Resolve, podlegają
tym samym zasadom konwersji. Informacje o obsłudze formatów MKV i WebM znajdziesz
w sekcji [Import](../import.md#media-handling-on-import).

Konwertowane są wyłącznie wiersze oznaczone jako **Obsługiwane** oraz **Przybliżone**;
wszystko inne jest pomijane.

| Funkcja Premiere Pro | Status | Efekt importu |
| --- | --- | --- |
| Wybór sekwencji | Przybliżone | Importowana jest tylko pierwsza sekwencja z pliku. Wyeksportuj pojedynczą sekwencję do XML, aby wybrać inną. |
| Nazwa projektu, klatki na sekundę i rozmiar płótna | Obsługiwane | Pobierane z sekwencji. Jeśli brakuje wymiarów, używany jest domyślny rozmiar płótna Shrimply. |
| Ścieżki wideo i dźwiękowe | Obsługiwane | Kolejność ścieżek oraz stan włączenia/wyciszenia zostają zachowane. |
| Rozdzielone ścieżki stereo (`.xml`) | Obsługiwane | Sparowane ścieżki kanałów stereo wyeksportowane przez Premiere są łączone z powrotem w jedną ścieżkę. |
| Klipy, cięcia, przerwy, przycięcia i włączenie klipów | Obsługiwane | Klipy wideo, obrazów i dźwięku powiązane z plikami zachowują zakres na osi czasu, przycięcia źródła, czas trwania oraz stan włączenia/wyciszenia. |
| Nakładające się klipy | Przybliżone | Przenoszone na sąsiednie ścieżki. |
| Lokalne ścieżki mediów | Obsługiwane | Rozwiązywane na podstawie projektu lub pliku XML. Natywny format `.prproj` korzysta również z zapisanych ścieżek względnych, gdy projekt i media są przenoszone razem. Pliki offline zachowują swoje ścieżki do ponownego połączenia. |
| Stała prędkość odtwarzania do przodu | Przybliżone | Zachowywana w natywnym formacie `.prproj`; pomijana w `.xml`. |
| Przejścia | Nieimportowane | Zamieniane na proste cięcia. Format `.xml` odtwarza pozycje cięć wokół przejść na podstawie ich wyrównania. |
| Odtwarzanie wstecz, stopklatki i mapowanie czasu | Nieimportowane | Pomijane. |
| Ścieżki danych i napisy | Nieimportowane | Pomijane. |
| Zagnieżdżone sekwencje i klipy wielokamerowe | Nieimportowane | Pomijane. |
| Generatory, tytuły i grafiki | Nieimportowane | Pomijane. |
| Efekty, klatki kluczowe, znaczniki i routing miksera | Nieimportowane | Pomijane. |
