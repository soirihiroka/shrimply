# Obszar roboczy

Utwórz projekt, ustaw wymiary płótna i liczbę klatek na sekundę, a następnie
pracuj w czterech panelach: Inspektorze po lewej, Podglądzie pośrodku,
Zakresach (Scopes) po prawej oraz Osi czasu na dole.

![Obszar roboczy Shrimply z menu Osi czasu po lewej stronie linijki czasu oraz Monitorem dźwięku po prawej stronie](../img/editor-workspace-scopes.svg)

## Elementy sterujące paska nagłówka

- Przełączaj lewy Inspektor (<kbd>Ctrl+1</kbd> / <kbd>⌘1</kbd>), dolną Oś czasu
  (<kbd>Ctrl+2</kbd> / <kbd>⌘2</kbd>) i prawy panel Zakresów za pomocą trzech
  przycisków paneli na pasku nagłówka.
- Kliknij nazwę projektu, aby ją zmienić, ikonę suwaków, aby otworzyć Ustawienia
  projektu (Ustawienia, Informacje i Historia), **Eksportuj** (<kbd>Ctrl+E</kbd>
  / <kbd>⌘E</kbd>), aby wyrenderować projekt, lub ikonę menu, aby otworzyć
  **Ustawienia** aplikacji (<kbd>Ctrl+,</kbd> / <kbd>⌘,</kbd>) oraz **Skróty**
  (<kbd>Ctrl+?</kbd> / <kbd>⌘?</kbd>).

## Inspektor, Zasobnik mediów i Źródło

Lewy panel dopasowuje wyświetlane karty do bieżącego zaznaczenia:

| Zaznaczenie | Wyświetlane karty | Przeznaczenie |
| --- | --- | --- |
| Brak zaznaczenia | Zasobnik mediów | Wyszukiwanie plików projektu, kliknięcie **+** (Importuj plik… lub Nowy plik Ebi), przeciąganie zasobów na ścieżki oraz zarządzanie synchronizacją z [Serwerem projektów](../servers/project-server.md). |
| Klip wideo lub dźwiękowy | Efekt, Źródło | Regulacja odtwarzania, przekształceń i [modyfikatorów](effects.md) w karcie Efekt lub przewijanie nieprzyciętego materiału źródłowego na jego własnej osi czasu w karcie Źródło bez przesuwania głowicy odtwarzania osi czasu. Kliknij Informacje (ⓘ), aby zobaczyć szczegóły strumieni. |
| [Klip Ebi](media.md#ebi-clips) | Efekt, Źródło (Źródło / Podgląd) | Karta Efekt wyświetla wejścia [`reflect(...)`](../ebi/variables.md#reflected-inputs) i połączenia Signals; Źródło przełącza między wbudowanym edytorem kodu Ebi a izolowanym podglądem sceny. |
| [Klip napisów](media.md#captions) | Tekst, Efekt, Źródło | Edycja tekstu i kierunku pisma w karcie Tekst albo włączenie nadpisań Układu i Wyglądu w karcie Efekt. |
| [Przejście](transitions.md) | Efekt, Źródło | Wybór rodzaju przejścia i krzywej w karcie Efekt lub odtworzenie demonstracji A/B w karcie Źródło. |
| Ścieżka lub Komentarz | Ścieżka / Inspekcja albo Komentarz | Włączanie lub wyłączanie ścieżek, ustawianie języka ścieżki napisów albo edycja notatek na osi czasu. |

## Pasek narzędzi podglądu

Wzdłuż lewej krawędzi płótna Podglądu:

- Kliknij bieżącą liczbę FPS, aby otworzyć inspektor wydajności (czasy klatek,
  Wyczyść i Kopiuj JSON).
- Przełączaj linie pomocnicze obszaru bezpiecznego i wyrównania (przewijaj, aby
  powiększać płótno, przeciągaj środkowym przyciskiem, aby przesuwać widok,
  kliknij środkowym przyciskiem, aby dopasować do okna).
- Gdy [Serwer wnioskowania](../servers/compute-server.md) udostępnia OCR,
  wstrzymaj odtwarzanie i kliknij Zaznaczanie tekstu, aby zaznaczyć i skopiować
  tekst bezpośrednio z wyrenderowanej klatki wideo.
- Zaznaczenie [klipu malowania](effects.md#paint-clips-and-tools) dopisuje do
  tego samego paska narzędzia rysowania wektorowego i kalki animacyjnej
  (onion-skin).

## Zakresy i Monitor dźwięku

Zakresy (Scopes) to prawy panel analityczny, niezależny od Inspektora.
Zaznaczenie klipu automatycznie przełącza Zakresy na domyślny widok dla danego
typu klipu, a górne menu pozwala w dowolnej chwili wybrać inny tryb:

| Aktywny klip | Tryb domyślny | Tryby dostępne na liście rozwijanej |
| --- | --- | --- |
| Klip wideo lub brak zaznaczenia | Przebieg (Waveform) | Przebieg i RGB Parade (działające na żywo analizatory kolorów GPU dla złożonej klatki). |
| Klip dźwiękowy | Spektrogram | Spektrogram, Widmo częstotliwości, Przebieg stereo (Lewy i Prawy), Przebieg oraz RGB Parade. |
| Klip Ebi | Drzewo elementów Ebi | Drzewo elementów na żywo u góry i obliczone właściwości stylu/układu poniżej, wraz z przyciskiem wybierania elementów na płótnie (oraz Przebiegiem i RGB Parade). |

### Miernik poziomu dźwięku na żywo

Kliknij prawym przyciskiem myszy nagłówek po lewej stronie linijki czasu, aby
otworzyć menu Osi czasu. Włącz **Pokaż monitor dźwięku**, aby wyświetlić
szczytowe poziomy stereo w dB przy prawej krawędzi osi czasu.
