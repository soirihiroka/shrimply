# Przejścia

Wejścia (intro) i wyjścia (outro) animują początek lub koniec pojedynczego klipu (także nad niższymi
ścieżkami lub przezroczystością). Przejścia cięcia łączą dwa stykające się klipy na tej samej
ścieżce.

![Przeciągnij górny narożnik do środka, aby utworzyć wejście lub wyjście. Kliknij górę cięcia, aby dodać przejście między klipami.](../img/editor-transitions.svg)

## Uchwyty i gesty na osi czasu

Przesuń kursor wzdłuż górnej krawędzi klipu. Celownik pojawia się w
narożnikach oraz w miejscu styku dwóch klipów.

1. Przeciągnij do środka z lewego górnego narożnika, aby utworzyć wejście, lub z prawego górnego narożnika,
   aby utworzyć wyjście. Przeciągnij uchwyt, aby dostosować czas trwania.
2. Aby dodać przejście cięcia, kliknij górną część cięcia w miejscu styku dwóch klipów.
   Najpierw usuń ewentualne wejście lub wyjście w tym miejscu. Na pustym cięciu przeciągnij w lewo dla
   wyjścia lub w prawo dla wejścia.
3. Przeciągnij dowolny zewnętrzny uchwyt, aby równomiernie zmienić długość przejścia po obu stronach
   cięcia. Przeciągnij górną krawędź między uchwytami, aby przesunąć cięcie.
4. Kliknij zacieniony obszar pod uchwytami, aby zbadać przejście w inspektorze.
   Otwórz **Źródło** w inspektorze, aby odtworzyć izolowany podgląd A/B (wyświetlający karty A
   i B, odtwarzanie pociągnięć, morfing tekstu lub mierniki audio A/B).
5. Aby usunąć przejście, przeciągnij jego uchwyt z powrotem do krawędzi klipu lub cięcia,
   aż czas trwania spadnie do zera. Nie naciskaj <kbd>Delete</kbd>,
   <kbd>Backspace</kbd> ani <kbd>D</kbd>, gdy zaznaczone jest przejście, ponieważ
   skróty usuwania skasują sam klip.

## Powiązane i rozłączone cięcia ruchome

Sześć wizualnych przejść cięcia (Szybki panoramowany ruch, Nagły zoom, Obrót, Sprężyste wypchnięcie, Przerzucenie i
Glitch) to presety ruchu udostępniające przełącznik **Powiązane** w inspektorze:

- Gdy opcja Powiązane jest włączona (domyślnie), klip wychodzący i wchodzący współdzielą
  dopasowany ruch i krzywe.
- Wyłącz Powiązane, aby przypisać klipowi wychodzącemu i wchodzącemu różne presety
  oraz krzywe ruchu (na przykład wyprowadzić klip obrotem, a kolejny
  wprowadzić sprężystym odbiciem).
- Gdy Powiązane jest wyłączone, menu Wychodzący i Wchodzący zawierają wyłącznie te sześć
  presetów ruchu. Włącz Powiązane z powrotem, aby wrócić do standardowych przenikań, takich jak
  Przenikanie lub Ścieranie.

## Wizualne wejścia i wyjścia

Wejścia i wyjścia są dostępne dla wszystkich klipów wizualnych z wyjątkiem elementów 3D (`OBJ` i
Gaussian Splatting), napisów oraz komentarzy. Każdy koniec klipu zachowuje własne
ustawienia.

| Klipy | Dostępne rodzaje | Uwagi |
| --- | --- | --- |
| Wszystkie klipy wizualne | Zanikanie, Wsuwanie, Wsuwanie + Zanikanie, Śmignięcie, Spadek, Wzniesienie, Pop, Zoom + Rozmycie, Włączanie TV / Wyłączanie TV, Przerzucenie, Glitch, Ścieranie, Przysłona, Ścieranie zegarowe, Zoom, Obrót, Rozmycie, Pikselizacja, Rozpuszczanie, Składanie trójkątne, Origami, Ścieranie smugami, Siatka | Pop i Spadek dodają sprężystość lub odbicie; Śmignięcie dodaje rozmycie kierunkowe; Zoom + Rozmycie pozwala wybrać punkt ostrości; Siatka odsłania kołami, kwadratami, rombami lub sześciokątami (ustaw Siłę kierunku na 0%, aby animować wszystkie komórki jednocześnie). |
| Klipy tekstowe | Morfing | Animuje litera po literze lub słowo po słowie. |
| Klipy Paint | Rysowanie | Odtwarza pociągnięcia z opcjami nakładania pociągnięć, czasu według długości i odsłaniania wypełnienia. |
| Klipy wektorowe (Tekst, Kształt, Paint, SVG, zwektoryzowany obraz) | Pisz / Wymazuj pisanie, Utwórz, Składanie faset, Koalescencja, Prąd konturowy, Miękka refrakcja, Morfologiczne wyłanianie, Żywe wypełnienie, Dyfuzja wsteczna / Dyfuzja | Wybierz kolejność Sekwencyjną lub Równoczesną dla ścieżek. |

## Przejścia cięcia i wyciszenia dźwięku

| Kategoria | Rodzaje |
| --- | --- |
| Wideo: standardowe | Przenikanie, Zanikanie przez kolor, Ścieranie, Morfing, Przysłona, Ścieranie zegarowe, Rozpuszczanie, Wsuwanie, Wypchnięcie, Zoom |
| Wideo: presety ruchu | Szybki panoramowany ruch (kierunek, rozmycie ruchu), Nagły zoom (siła), Obrót (rotacja), Sprężyste wypchnięcie (kierunek), Przerzucenie (perspektywa), Glitch (siła) |
| Dźwięk: wejście i wyjście | Wyciszenie z wybieraną krzywą interpolacji |
| Dźwięk: przejście cięcia | Równa moc lub Liniowe |
