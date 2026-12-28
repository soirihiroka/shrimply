# Oś czasu

## Ścieżki

| Ścieżka | Zawartość |
| --- | --- |
| Wideo | Nagrania, obrazy, tekst, kształty, rysunki Paint, sceny 3D i klipy proceduralne. Wyższe ścieżki rysują się nad niższymi. |
| Dźwięk | Muzyka, dialogi, nagrania i generowana mowa. |
| Napisy | Zsynchronizowane napisy, które można wyrenderować w wideo lub [wyeksportować osobno](export.md#captions-and-plain-text). |
| Komentarze | Kolorowe notatki na osi czasu wykluczone z podglądu i eksportu. |

Kliknij <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="Dodaj"> **Dodaj**
w nagłówku ścieżki (lub przeciągnij pliki z menedżera plików albo Kosza mediów), aby umieścić
media w pozycji głowicy odtwarzania. Gdy zaznaczonych jest wiele ścieżek tego samego typu,
plik zostanie dodany do każdej z nich. Nowo utworzone elementy kończą się przed następnym klipem na
tej ścieżce.

Aby zamienić napisy w edytowalny tekst, zaznacz jeden lub więcej napisów, kliknij jeden z nich prawym przyciskiem myszy i wybierz **Konwertuj na klipy tekstowe**. Każdy zaznaczony napis przenosi się na nową ścieżkę wideo odpowiadającą jego ścieżce źródłowej i zachowuje swój czas początkowy i końcowy. Niezaznaczone napisy pozostają na miejscu.

Aby zastąpić całą ścieżkę napisów, kliknij jej nagłówek prawym przyciskiem myszy i wybierz **Konwertuj na ścieżkę wideo**. Przekonwertowany tekst pojawia się w obrazie wideo i nie jest już uwzględniany przy eksporcie napisów. Cofnij przywraca oryginalne napisy.

## Pasek narzędzi i tryby kolizji podczas przeciągania

Pionowy pasek na lewej krawędzi osi czasu steruje przyciąganiem,
narzędziami kursora oraz zachowaniem, gdy przeciągany klip nakłada się na istniejące klipy:

| Grupa | Narzędzie | Skrót | Zachowanie |
| --- | --- | --- | --- |
| Przyciąganie | Magnes | <kbd>N</kbd> | Przyciąga przesunięcia, przycięcia i cięcia do głowicy odtwarzania, krawędzi klipów, cykli powtarzania oraz [wykrytych uderzeń rytmu](#beat-detection). |
| Kursor | Wskaźnik | <kbd>V</kbd> | Zaznaczanie, przeciąganie i przycinanie klipów (<kbd>Alt+X</kbd> przełącza między Wskaźnikiem a Cięciem). |
| Kursor | Cięcie | <kbd>C</kbd> | Kliknij klip, aby podzielić go w tej klatce. |
| Tryb przeciągania | Nadpisz / Wstaw | <kbd>Alt+O</kbd> | Przycina lub dzieli leżące pod spodem klipy w miejscu upuszczenia klipu. |
| Tryb przeciągania | Blokuj | <kbd>Alt+B</kbd> | Zatrzymuje przeciągane klipy na sąsiednich klipach na tej samej ścieżce. |
| Tryb przeciągania | Nowa ścieżka | <kbd>Alt+N</kbd> | Umieszcza kolidujące klipy na nowej ścieżce zamiast je nadpisywać. |

## Edycja, grupy i zwinięte sekwencje

- Przeciągnij lewą lub prawą krawędź klipu, aby go przyciąć, naciśnij <kbd>S</kbd>, aby podzielić wszystkie
  ścieżki na pozycji głowicy odtwarzania (<kbd>Ctrl+K</kbd> / <kbd>⌘K</kbd> dzieli tylko zaznaczone
  klipy), lub naciśnij <kbd>Q</kbd> i <kbd>W</kbd>, aby przyciąć z przesunięciem początek lub koniec klipu
  do głowicy odtwarzania.
- Zaznacz klipy (lub kliknij pustą przerwę na ścieżce) i naciśnij <kbd>D</kbd> albo
  <kbd>Delete</kbd>, aby usunąć; użyj <kbd>Shift+D</kbd> lub <kbd>Shift+Delete</kbd>,
  aby usunąć z przesunięciem i zamknąć przerwę. W wersji desktopowej kliknij prawym przyciskiem klip audio i
  wybierz **Usuń ciszę**, aby automatycznie wyciąć ciche fragmenty.
- Naciśnij <kbd>Ctrl+G</kbd> / <kbd>⌘G</kbd>, aby zgrupować klipy tak, by poruszały się razem
  (<kbd>Ctrl+Shift+G</kbd> / <kbd>⌘⇧G</kbd> rozgrupowuje).
- Kliknij prawym przyciskiem zaznaczone klipy i wybierz **Złóż sekwencję**, aby zagnieździć je bezpośrednio na
  osi czasu. Wewnątrz rozwiniętej zwiniętej sekwencji kliknij prawym przyciskiem, aby dodać ścieżki u góry
  lub u dołu, przenieść klipy z powrotem na zewnątrz albo wybrać **Odłącz folder**, aby wydzielić
  niezależną kopię.

## Wykrywanie rytmu

Shrimply potrafi analizować klipy rytmiczne i muzyczne, rysując linie taktów i uderzeń w poprzek
osi czasu, co ułatwia montaż do rytmu.

![Siatka wykrywania rytmu z ciągłymi zielonymi liniami taktów z kropkami co czwarte uderzenie i przerywanymi zielonymi liniami uderzeń](../img/editor-beat-grid.svg)


### Włączanie przyciągania do rytmu

Przyciąganie do rytmu łączy analizę poszczególnych klipów z przyciąganiem na osi czasu:

1. Zaznacz klip audio oparty na pliku i włącz **Detekcja rytmu** na
   karcie Efekt w inspektorze (lub kliknij prawym przyciskiem klip audio na osi czasu i
   wybierz **Włącz wykrywanie rytmu**).
2. Włącz Magnes (<kbd>N</kbd>) na pasku narzędzi.
3. Kliknij prawym przyciskiem nagłówek po lewej stronie linijki czasu, aby otworzyć menu Osi czasu.
   Sprawdź, czy opcja **Pokaż uderzenia rytmu** jest włączona (domyślnie).

### Odczytywanie i usuwanie znaczników rytmu

- Co 4. uderzenie (takt) rysuje ciągłą zieloną linię przez ścieżki z zieloną
  kropką na klipie audio; pośrednie uderzenia rysują przerywane zielone linie. Oddalanie widoku
  ukrywa najpierw linie uderzeń, a przy dużym oddaleniu także linie taktów.
- Znaczniki automatycznie podążają za [prędkością odtwarzania](effects.md#built-in-clip-cards) klipu
  (w tym odtwarzaniem wstecz) i trybem powtarzania, dopasowując się do siatki klatek
  projektu.
- Klipy bez stabilnego pulsu zgłaszają komunikat *Nie wykryto wiarygodnego rytmu*. Znaczniki rytmu
  są automatyczne i nie można ich ręcznie przeciągać; wyłącz **Detekcja rytmu** na
  klipie, aby je usunąć.

## Nagrywanie i przechwytywanie na żywo

- Przesuń głowicę odtwarzania do czasu rozpoczęcia i kliknij ikonę Nagrywaj w nagłówku ścieżki wideo lub dźwiękowej. Podczas przechwytywania działa odtwarzanie, które zatrzymuje się automatycznie przed kolejnym klipem na tej ścieżce.
- Kliknij prawym przyciskiem myszy ikonę Nagrywaj na ścieżce, aby wybrać między wejściami mikrofonowymi, **Nagrywaniem ekranu** (komputer) lub wejściami kamer (przeglądarka).
- Wybierz **Dodaj → Dodaj klip… → Wideo na żywo** lub **Mikrofon na żywo**, aby umieścić wielokrotnego użytku gniazdo przechwytywania na osi czasu i sterować nagrywaniem z Inspektora.
- W systemie Android wybierz klip **Wideo na żywo** i wybierz kamerę w **Wejście na żywo**. Stuknij **Włącz kamerę** dla projektu lokalnego lub **Udostępnij kamerę w projekcie** dla projektu współdzielonego. Zezwól na dostęp do kamery i stuknij **Nagraj klip**. Przechwytywanie obejmuje tylko obraz. Opuszczenie edytora zatrzymuje kamerę.

## Skróty klawiszowe i presety

Naciśnij <kbd>Ctrl+?</kbd> / <kbd>⌘?</kbd> (lub wybierz **Skróty** z
menu projektu), aby wyszukiwać i dostosowywać skróty we wszystkich dziewięciu zakresach albo
importować i eksportować pliki `shrimply-shortcuts.toml`. Wybór presetów obejmuje
Shrimply (domyślny), Premiere Pro, DaVinci Resolve, Final Cut Pro, Kdenlive,
VEGAS Pro, CapCut, Windows i Bog.

| Domyślny skrót | Akcja |
| --- | --- |
| <kbd>Space</kbd>, <kbd>K</kbd>, <kbd>L</kbd> | Odtwórz/Wstrzymaj, Wstrzymaj i Odtwarzaj do przodu (naciśnij <kbd>L</kbd> ponownie, aby przyspieszyć) |
| <kbd>Left</kbd> / <kbd>Right</kbd> (<kbd>Shift</kbd> dla ±5) | Przejście o 1 klatkę (lub 5 klatek) |
| <kbd>Up</kbd> / <kbd>Down</kbd> | Skok do poprzedniego lub następnego punktu cięcia |
| <kbd>S</kbd> / <kbd>Ctrl+K</kbd> (<kbd>⌘K</kbd>) | Podziel wszystkie ścieżki / podziel zaznaczone klipy na pozycji głowicy |
| <kbd>Q</kbd> / <kbd>W</kbd> | Przytnij z przesunięciem początek lub koniec klipu do głowicy odtwarzania |
| <kbd>D</kbd> / <kbd>Shift+D</kbd> | Usuń zaznaczenie lub przerwę / usuń zaznaczenie z przesunięciem |
| <kbd>Ctrl+D</kbd> (<kbd>⌘D</kbd>) / <kbd>Ctrl+R</kbd> (<kbd>⌘R</kbd>) | Duplikuj zaznaczenie / zmień prędkość klipu |
| <kbd>Ctrl+Shift+V</kbd> (<kbd>⌘⇧V</kbd>) | Zastąp właściwości w zaznaczonych klipach |
| <kbd>Z</kbd> / <kbd>F11</kbd> (<kbd>⌘⌃F</kbd>) | Przełącz powiększenie osi czasu / podgląd pełnoekranowy |
