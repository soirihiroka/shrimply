# Final Cut Pro

Otwórz eksport XML programu Final Cut Pro (`.fcpxml`) lub pakiet (`.fcpxmld`). Jeśli okno
wyboru pliku otwiera `.fcpxmld` jako folder, wybierz znajdujący się w nim plik `Info.fcpxml`. W programie
Final Cut Pro aktywuj oś czasu i wybierz **Plik → Eksportuj XML**. Informacje o starszym
formacie Final Cut Pro 7 XML (`.xml`, element główny `xmeml`) znajdziesz na stronie
[Adobe Premiere Pro](premiere.md). Zobacz
[Importuj](../import.md#media-handling-on-import), aby uzyskać informacje o obsłudze plików MKV i WebM.

Konwertowane są wyłącznie wiersze oznaczone poniżej jako **Obsługiwane** i **Przybliżone**;
wszystkie pozostałe elementy są pomijane.

| Funkcja Final Cut Pro | Status | Co otrzymujesz |
| --- | --- | --- |
| Wybór projektu | Przybliżone | Importowana jest tylko pierwsza oś czasu projektu z eksportu. Eksportuj po jednym projekcie naraz, aby utworzyć osobne projekty w Shrimply. |
| Nazwa projektu, rozmiar płótna i klatki na sekundę | Obsługiwane | Nazwa projektu pochodzi z elementu projektu (w razie braku używana jest nazwa pliku); rozmiar płótna i liczba klatek na sekundę pochodzą z formatu sekwencji (lub nazwy predefiniowanego formatu), a w przypadku ich braku przyjmowane są wartości domyślne Shrimply. |
| Wątki (storylines), podpięte klipy i przerwy | Obsługiwane | Główny wątek, wątki podrzędne, podpięte tory i przerwy zaczynające się od zera względem `tcStart`. Montaże podklatkowe są przyciągane do siatki klatek; montaże krótsze niż jedna klatka są pomijane. |
| Klipy wideo, obrazy nieruchome i klipy dźwiękowe | Obsługiwane | Klipy oparte na plikach zachowują przycięcia, rozdzielone edycje dźwięku, wybór strumienia, stan włączenia oraz grupowanie wideo/dźwięku. Ścieżki dźwiękowe są rozdzielane według torów i ról. |
| Odwołania do multimediów i pliki proxy | Obsługiwane | Rozwiązuje adresy URL `file:` oraz ścieżki względne względem folderu XML. Preferuje oryginalne multimedia i przełącza się na pliki proxy, gdy brak oryginalnej ścieżki. Lokalne pliki offline zachowują swoje ścieżki w celu ponownego powiązania. |
| Klipy złożone i zsynchronizowane | Przybliżone | Spłaszczane do edytowalnych klipów na osi czasu. Korekty wizualne na poziomie kontenera są pomijane. |
| Klipy wielokamerowe (multicam) | Przybliżone | Spłaszczane do jawnie wybranych ujęć. Klipy bez jawnego wyboru ujęcia są pomijane. |
| Przesłuchania (auditions) | Przybliżone | Importowany jest tylko aktywny klip. |
| Dopasowanie przestrzenne i transformacje | Przybliżone | Statyczne dopasowanie, wypełnienie, brak, skala, pozycja, punkt zakotwiczenia i obrót dla klipów multimedialnych. Animacja klatek kluczowych jest redukowana do wartości statycznych; modyfikacje na kontenerach lub tytułach są pomijane. |
| Krycie i tryby mieszania | Przybliżone | Statyczne krycie na klipach multimedialnych jest zachowywane; wszystkie tryby mieszania stają się trybem Zwykłym. |
| Głośność klipu i kanały dźwiękowe | Przybliżone | Statyczna głośność w dB (w tym wzmocnienie kontenera) jest przenoszona; dźwięk jest wyciszany, gdy wszystkie kanały lub role są wyłączone. Animowana głośność jest redukowana do wartości statycznych. |
| Napisy i tytuły | Przybliżone | Czas wyświetlania i edytowalny tekst są przenoszone z domyślnym stylem Shrimply (napisy grupowane według roli; tytuły jako klipy tekstowe). Tytuły bez tekstu są pomijane. |
| Znaczniki i znaczniki rozdziałów | Przybliżone | Stają się komentarzami wraz z ich tekstem i czasem trwania (co najmniej jedną klatką). |
| Przejścia | Nieimportowane | Stają się prostymi cięciami. |
| Zmiana czasu trwania (`timeMap`, `conform-rate`) | Nieimportowane | Pomijane. |
| Efekty, maski, korekcje kolorów, generatory i szablony Motion | Nieimportowane | Pomijane. |
