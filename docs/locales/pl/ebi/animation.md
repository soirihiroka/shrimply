# Animacja

Ebi rozmieszcza animacje w czasie w taki sam sposób, w jaki [Box](layout.md) rozmieszcza elementy w przestrzeni. `Animation` planuje wykonanie swoich elementów potomnych. Jej właściwości `gap`, `padding` oraz `margin` przyjmują czasy trwania, takie jak `250ms`, podczas gdy kształty nadal używają punktów lub wartości procentowych do określania swojego położenia.

```ebi-demo-open
fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} font_weight={650} fill="light1" position={[x, 37%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let rise = [0%, -44%]
let fall = [0%, 44%]

fn bob(item: Element, leg: Duration): Animation {
    return <Animation flow="sequence">
        {item.shift(rise, duration=leg, ease="smootherstep")}
        {item.shift(fall, duration=leg, ease="smootherstep")}
    </Animation>
}

fn square(x: Percent, color: Color): Element {
    return <Box w-32 h-32 rounded-6 fill={color} position={[x, 16%]}
        x_align={Align.Center} y_align={Align.Center} />
}

let blue = square(-33%, Color("blue3"))
let violet = square(-11%, Color("purple3"))
let orange = square(11%, Color("orange2"))
let green = square(33%, Color("green3"))

<Animation>
    {caption(-33%, "Parallel")}
    {caption(-11%, "Sequence")}
    {caption(11%, "Offset")}
    {caption(33%, "Repeat")}
    {blue}{violet}{orange}{green}
</Animation>

<Animation duration={3s}>
    <Animation flow="parallel">
        {bob(blue, 950ms)}
        {blue.rotate_to(180deg, duration=1.9s, ease="linear")}
    </Animation>
    <Animation flow="sequence" padding={150ms} gap={180ms}>
        {violet.shift(rise, duration=650ms, ease="smootherstep")}
        <Animation margin_start={150ms}>
            {violet.rotate_to(180deg, duration=650ms, ease="linear")}
        </Animation>
        {violet.shift(fall, duration=650ms, ease="smootherstep")}
    </Animation>
    <Animation position_mode="absolute" offset={750ms}>
        {bob(orange, 650ms)}
    </Animation>
    {bob(green, 350ms).repeat(4)}
</Animation>
```


## Przepływ i odstępy

| Opcja | Wpływ na oś czasu |
| --- | --- |
| `flow="parallel"` | Elementy potomne są domyślnie uruchamiane jednocześnie. Każdy ma własny czas trwania. Grupa o automatycznym rozmiarze przyjmuje długość najdłuższego elementu w przepływie powiększoną o własne dopełnienie. |
| `flow="sequence"` | Elementy potomne odtwarzane są po kolei. Instrukcje animacji najwyższego poziomu również odtwarzane są po kolei. |
| `gap` | Wstawia odstęp czasowy między sąsiednimi elementami potomnymi w sekwencji. |
| `stagger={150ms}` | W przepływie równoległym dodaje 150ms do opóźnienia startu każdego kolejnego dziecka. Dzieci pozycjonowane absolutnie zachowują własny czas i nie wliczają się do opóźnienia. |
| `padding`, `padding_start`, `padding_end` | Rezerwują czas na początku i na końcu grupy. `padding` ustawia obie strony, a atrybuty dla poszczególnych stron mogą go nadpisać. |
| `margin`, `margin_start`, `margin_end` | Rezerwują czas wokół elementu potomnego w przepływie jego elementu nadrzędnego. `margin` ustawia obie strony. |
| `wait(500ms)` | Dodaje jawną pauzę jako element potomny lub instrukcję najwyższego poziomu. |
| `wait_until("reveal", at=2s)` | Wstrzymuje bieżącą scenę do dwóch sekund od początku źródła Ebi. |


### Synchronizacja z narracją

Używaj `wait_until` bezpośrednio w skrypcie wejściowym, raz dla każdej unikalnej nazwy literałowej. Znacznik (cue) musi wypadać w momencie zakończenia poprzedniej animacji lub później. Kolejna akcja startuje w punkcie znacznika, więc edycja wcześniejszej pauzy pozostawia późniejsze znaczniki w ich wyznaczonych czasach.

```ebi-scene
scenes/cues.ebi
```

W Shrimply przeciągnij nazwę wzdłuż dolnej krawędzi klipu Ebi, aby zmienić jej czas dla tego klipu. Znacznik przyciąga się do klatki projektu i pozostaje w obrębie dostępnych pauz. Puść, aby zapisać jedną edycję, albo cofnij, aby przywrócić poprzedni czas. Uchwyty przycinania klipu mają pierwszeństwo na krawędziach. Etykiety pojawiają się na oryginalnym przebiegu na najwyższym poziomie. Czas możesz też edytować w inspektorze, również wtedy, gdy etykiety są zbyt blisko siebie, by się wyświetlić. CLI akceptuje nadpisanie czasu trwania, np. `--set cue.reveal='"3/2s"'`.

## Wyrównywanie w ustalonym czasie trwania

Ustaw `duration` grupy, aby nadać jej okno czasowe. Użyj `justify`, aby rozdzielić wolny czas wewnątrz tego okna po uwzględnieniu dopełnień, odstępów i marginesów. Każdy z poniższych kwadratów ma takie samo uniesienie, powrót i trzysekundowe okno.

```ebi-demo-open
type Alignment = "start" | "center" | "end" | "between" | "around" | "evenly"

fn compare(x: Percent, mode: Alignment): Animation {
    let tile = <Box w-22 h-22 rounded-5 bg-blue3 position={[x, 20%]}
        x_align={Align.Center} y_align={Align.Center} />
    return <Animation>
        <Text font_size={10pt} fill="light1" position={[x, 39%]}
            x_align={Align.Center} y_align={Align.Center}>{mode}</Text>
        {tile}
        <Animation flow="sequence" duration={3s} justify={mode}>
            {tile.shift([0%, -50%], duration=550ms, ease="smootherstep")}
            {tile.shift([0%, 50%], duration=550ms, ease="smootherstep")}
        </Animation>
    </Animation>
}

<Animation>
    {compare(-40%, "start")}
    {compare(-24%, "center")}
    {compare(-8%, "end")}
    {compare(8%, "between")}
    {compare(24%, "around")}
    {compare(40%, "evenly")}
</Animation>
```

- `start`, `center` oraz `end` umieszczają sekwencję jako jeden blok. W przepływie równoległym `center` i `end` wyrównują każdy element potomny względem okna indywidualnie.
- `between` umieszcza cały wolny czas między ruchami, dzięki czemu ten kwadrat pozostaje na górze najdłużej.
- `around` przydziela zewnętrznym krawędziom połowę wolnego czasu przypadającego na odstęp między ruchami. `evenly` przydziela każdej przestrzeni taki sam udział.

## Rozmiar, przesunięcie i przycinanie grupy

| Opcja | Wpływ na oś czasu |
| --- | --- |
| `duration="auto"` | Wartość domyślna. Mierzy elementy potomne grupy znajdujące się w przepływie. |
| `duration="match_parent"` | Używa czasu trwania zawartości ograniczonego elementu nadrzędnego po odjęciu dopełnienia i marginesów elementu potomnego. Nadaj elementowi nadrzędnemu stały czas trwania lub czas trwania wyznaczony na podstawie jego własnego elementu nadrzędnego. |
| `offset` | Przesuwa element potomny wcześniej lub później względem zaplanowanego początku. Element pozycjonowany relatywnie zachowuje swoje pierwotne miejsce w sekwencji. |
| `position_mode="absolute"` | Umieszcza element potomny względem początku zawartości elementu nadrzędnego, powiększonego o jego przesunięcie i margines początkowy. Zajmuje zero czasu w przepływie elementu nadrzędnego. |
| `overflow="hidden"` | Wartość domyślna. Przycina akcje potomne do okna grupy. Przycięty ruch zatrzymuje wartość osiągniętą na granicy okna. |
| `overflow="visible"` | Pozwala elementom potomnym działać dalej poza oknem grupy, w ramach nadrzędnych ograniczeń czasowych. |


```ebi-demo-open
fn marker(x: Percent, color: Color): Element {
    return <Box w-30 h-30 rounded-6 fill={color} position={[x, 18%]}
        x_align={Align.Center} y_align={Align.Center} />
}

fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} fill="light1" position={[x, 39%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let blue = marker(-33%, Color("blue3"))
let purple = marker(-11%, Color("purple3"))
let orange = marker(11%, Color("orange2"))
let green = marker(33%, Color("green3"))
let rise = [0%, -46%]
let fall = [0%, 46%]

fn round_trip(item: Element, clipping: "hidden" | "visible"): Animation {
    return <Animation flow="sequence" duration={1.5s} overflow={clipping}>
        {item.shift(rise, duration=1s, ease="linear")}
        {item.shift(fall, duration=1s, ease="linear")}
    </Animation>
}

<Animation>
    {caption(-33%, "Fill time")}
    {caption(-11%, "Start early")}
    {caption(11%, "Clip")}
    {caption(33%, "Overflow")}
    {blue}{purple}{orange}{green}
</Animation>

<Animation duration={3s} padding={250ms}>
    <Animation duration="match_parent" target={blue}>
        <MoveTo to={Curve(points=[[-33%, 18%], [-33%, -28%], [-33%, 18%]])}
            duration="match_parent" ease="linear" />
    </Animation>
    <Animation flow="sequence" padding_start={250ms} gap={150ms}>
        <Animation offset={-250ms}>
            {purple.shift(rise, duration=750ms, ease="linear")}
        </Animation>
        {purple.shift(fall, duration=750ms, ease="linear")}
    </Animation>
    {round_trip(orange, "hidden")}
    {round_trip(green, "visible")}
</Animation>
```

## Ponowne użycie i powtarzanie planu

Przypisz `Animation` do zmiennej lub zwróć ją z funkcji, a następnie umieść w miejscu, w którym ma zostać odtworzona. Funkcja `bob` w przykładzie zwraca sekwencję. Wywołanie `bob(green, 350ms).repeat(4)` odtwarza ją cztery razy równolegle z pozostałymi obiektami. Użyj `.repeat(forever)` dla dodatniego, skończonego cyklu, który powtarza się bez końca. Stałe okno nadrzędne może przyciąć nieskończoną pętlę. Użyj `wait(forever)`, aby zatrzymać bieżącą klatkę na czas nieokreślony.

## Metody animacji

Wywołuj te metody na elemencie lub liście elementów. Akcja uwidacznia swój obiekt docelowy w chwili rozpoczęcia. Aby wyświetlić element wizualny wcześniej, umieść jego nazwę lub kod XML bezpośrednio w skrypcie albo jako element potomny `Animation`. W razie potrzeby ustaw `duration` i `ease`. Domyślny czas trwania to `300ms`. Ruch domyślnie używa `"spring"`, a zanikanie, wypełnienie i odsłanianie domyślnie używają `"smootherstep"`.

| Metoda | Działanie |
| --- | --- |
| `move_to([x, y])`, `shift([dx, dy])` | Ustawia pozycję lub dodaje przesunięcie. Używa jednostek długości lub procentów. |
| `rotate_to(angle)`, `scale_to(number)` | Obraca lub skaluje. `Box` obraca się wokół środka swojego wyliczonego prostokąta układu. |
| `transform_to(to)` | Przekształca kształt w kształt docelowy przy zachowaniu tożsamości obiektu docelowego. |
| `transform_from_copy(from)` | Animuje obiekt docelowy z kopii źródła, pozostawiając źródło na miejscu. |
| `fill_to(color)` | Zmienia wypełnienie. |
| `fade_in()`, `fade_out()` | Animuje krycie. |
| `create()`, `uncreate()` | Rysuje lub wymazuje kontur wektorowy. |
| `write()`, `unwrite()` | Obrysowuje i wypełnia lub wymazuje kontur. |
| `grow_from_center()`, `shrink_to_center()` | Skaluje wyśrodkowany, nieobrócony element o stałym rozmiarze. |
| `expand_x(origin=50%)`, `stretch_x_to(number, origin=50%)` | Odsłania lub skaluje poziomo od punktu odniesienia. |
| `ripple(origin=[0.5, 0.5], tint=..., grain=1)` | Odtwarza przejściową falę nacisku na elemencie `Box` (`[0, 0]` w lewym górnym rogu do `[1, 1]` w prawym dolnym; domyślny czas trwania `825ms`). |

Użyj `animate(input, to=value, duration=1s)`, aby zmienić [zmienną mutowalną](variables.md). Przekaż `curve=`, aby animować przez [klatki kluczowe](types/curves.md).

### Znaczniki XML animacji

Każda metoda animacji elementu ma również odpowiadający jej znacznik pisany wielką literą (np. `<MoveTo>`, `<Shift>`, `<RotateTo>`, `<ScaleTo>`, `<FadeIn>`, `<FadeOut>`, `<FillTo>`, `<Create>`, `<Write>`, `<TransformTo>` oraz `<Ripple>`), który dziedziczy `target={element}` z otaczającej grupy `<Animation target={...}>` (jak w powyższym przykładzie `duration="match_parent"`).

### Przekształcanie kształtów

```ebi-scene
scenes/transform.ebi
```


Przekaż listy równej długości, aby przekształcać kilka kształtów jednocześnie. Parowanie odbywa się zgodnie z kolejnością list. Przy `match_shapes=true` w pierwszej kolejności parowane są identyczne geometrie lokalne, z pominięciem położenia, obrotu, skali i koloru. Pozostałe kształty są parowane po kolei.

Używaj statycznych elementów `Path` lub pustych elementów `Box` ze stałymi wymiarami i jednolitym wypełnieniem. Paruj otwarte obrysy z otwartymi, zamknięte z zamkniętymi, a wypełnione kształty z wypełnionymi. Dla każdej pary stosuj te same współrzędne rodzica, wyrównanie, styl obrysu, obramowanie, efekty, rozciąganie i odsłanianie. Dla wyśrodkowanej ścieżki ustaw oba wyrównania Box na `Align.Center`. Dopełnienie, przycinanie i materiały pozostaw na kontenerowym Box. Przekształcenie steruje jednocześnie kształtem, położeniem, obrotem, skalą, wypełnieniem i przezroczystością.

## Kontrole wizualne

Użyj `assert(inside_canvas(card), at=1s)`, aby wykryć element wychodzący poza ekran. Inne relacje to `above`, `below`, `left_of`, `right_of`, `contains`, `overlaps`, `disjoint` oraz `touches`. Na przykład `always(one.above(two))` sprawdza całą animację.
