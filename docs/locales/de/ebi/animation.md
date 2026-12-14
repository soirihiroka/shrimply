# Animation

Ebi ordnet Animationen zeitlich genauso an, wie eine [Box](elements/box.md) Elemente räumlich anordnet. Eine `Animation` plant ihre Kindelemente zeitlich ein. Ihre Attribute `gap`, `padding` und `margin` akzeptieren Zeitdauern wie `250ms`, während Formen für ihre Positionen weiterhin Punkte oder Prozentwerte verwenden.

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

Das blaue und das violette Quadrat haben getrennte Bewegungs- und Rotationsaktionen. Das blaue Quadrat wippt und rotiert gleichzeitig. Das violette Quadrat steigt auf, pausiert für den `gap` plus den vorlaufenden `margin` der Drehung, dreht sich auf der Stelle und bewegt sich dann wieder nach unten. Das orangefarbene Quadrat startet bei `750ms` und das grüne Quadrat durchläuft vier kurze Zyklen. Versuche einmal, den `gap` des violetten Quadrats auf `0ms` oder den `offset` des orangefarbenen Quadrats auf `1s` zu ändern.

## Ablauf und Abstände

| Steuerung | Auswirkung auf die Zeitleiste |
| --- | --- |
| `flow="parallel"` | Kindelemente laufen standardmäßig gleichzeitig. Jedes hat seine eigene Dauer. Eine automatisch bemessene Gruppe übernimmt die längste Zeitspanne im Ablauf plus ihr eigenes Padding. |
| `flow="sequence"` | Kindelemente werden nacheinander abgespielt. Animationsanweisungen auf oberster Ebene werden ebenfalls der Reihe nach abgespielt. |
| `gap` | Fügt Zeit zwischen benachbarten Kindelementen in einer Sequenz ein. |
| `padding`, `padding_start`, `padding_end` | Reservieren Zeit am Anfang und Ende einer Gruppe. `padding` setzt beide Seiten, und die seitenspezifischen Attribute können diesen Wert überschreiben. |
| `margin`, `margin_start`, `margin_end` | Reservieren Zeit um ein Kindelement herum im Ablauf seines Elternelements. `margin` setzt beide Seiten. |
| `wait(500ms)` | Fügt eine explizite Pause als Kindelement oder als Anweisung auf oberster Ebene hinzu. |

Verschachtle die beiden Abläufe, um unabhängige Sequenzen innerhalb einer parallelen Gruppe aufzubauen. In der Demo bilden die Auf- und Abwärtsbewegung des blauen Quadrats eine Sequenz, während seine Rotation parallel dazu läuft.

## Abläufe in einer festen Dauer ausrichten

Setze `duration` einer Gruppe, um ihr ein Zeitfenster zu geben. Verwende `justify`, um verbleibende freie Zeit innerhalb dieses Fensters nach Padding, Gaps und Margins zu verteilen. Jedes der folgenden Quadrate hat denselben Aufstieg, dieselbe Rückkehr und dasselbe Zeitfenster von drei Sekunden.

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

- `start`, `center` und `end` platzieren die Sequenz als Block. Im parallelen Ablauf richten `center` und `end` jedes Kindelement einzeln am Zeitfenster aus.
- `between` legt die gesamte freie Zeit zwischen die Bewegungen, sodass dieses Quadrat am längsten oben bleibt.
- `around` weist den äußeren Rändern halb so viel freie Zeit zu wie dem Zwischenraum zwischen den Bewegungen. `evenly` weist jedem Zwischenraum denselben Anteil zu.

## Gruppen bemessen, versetzen und beschneiden

| Steuerung | Auswirkung auf die Zeitleiste |
| --- | --- |
| `duration="auto"` | Der Standardwert. Misst die im Ablauf befindlichen Kindelemente der Gruppe. |
| `duration="match_parent"` | Verwendet die Inhaltsdauer des begrenzten Elternelements nach Abzug von Padding und den Margins des Kindelements. Gib dem Elternelement eine feste Dauer oder eine Dauer, die aus seinem eigenen Elternelement aufgelöst wird. |
| `offset` | Verschiebt ein Kindelement gegenüber seinem geplanten Start nach vorne oder hinten. Ein relativ positioniertes Kindelement behält seinen ursprünglichen Platz in der Sequenz. |
| `position_mode="absolute"` | Platziert ein Kindelement ausgehend vom Inhaltsbeginn des Elternelements zuzüglich seines `offset` und des vorlaufenden `margin`. Es beansprucht keine Zeit im Ablauf des Elternelements. |
| `overflow="hidden"` | Der Standardwert. Schneidet Kindaktionen am Zeitfenster der Gruppe ab. Eine abgeschnittene Bewegung behält den Wert bei, den sie an der Grenze erreicht hat. |
| `overflow="visible"` | Lässt Kindelemente über das Zeitfenster der Gruppe hinaus weiterlaufen, sofern keine umschließenden Zeitgrenzen dies einschränken. |

Das blaue Quadrat benötigt das gesamte Zeitfenster inklusive Padding für die Auf- und Abwärtsbewegung. Der Aufstieg des violetten Quadrats beginnt in seiner Sequenz `250ms` früher, während seine Rückkehr ihren ursprünglichen Startzeitpunkt beibehält. Das orangefarbene Quadrat friert auf halbem Weg nach unten ein, sobald seine Gruppe endet. Das grüne Quadrat führt dieselbe Bewegung vollständig aus, weil seine Gruppe Überlauf zulässt.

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

## Ablaufplan wiederverwenden und wiederholen

Weise eine `Animation` einer Variablen zu oder gib sie aus einer Funktion zurück und platziere sie dann dort, wo sie abgespielt werden soll. Die Funktion `bob` der Demo gibt eine Sequenz zurück. `bob(green, 350ms).repeat(4)` spielt sie viermal parallel zu den anderen Objekten ab. Verwende `.repeat(forever)` für einen positiven, endlichen Zyklus, der fortlaufend weiterläuft. Ein festes umschließendes Zeitfenster kann eine unendliche Schleife abschneiden. Verwende `wait(forever)`, um das aktuelle Einzelbild unbegrenzt zu halten.

## Animationsmethoden

Rufe diese Methoden auf einem Element oder einer Liste von Elementen auf. Eine Aktion blendet ihr Ziel ein, sobald sie startet. Um ein visuelles Element früher anzuzeigen, platziere seinen Namen oder sein XML direkt im Skript oder als Kindelement einer `Animation`. Setze `duration` und `ease` nach Bedarf. Die Standarddauer beträgt `300ms`. Bewegungen verwenden standardmäßig `"spring"`, während Ein-/Ausblenden, Füllen und Aufdecken standardmäßig `"smootherstep"` verwenden.

| Methode | Wirkung |
| --- | --- |
| `move_to([x, y])`, `shift([dx, dy])` | Setzt eine Position oder fügt einen Versatz hinzu. Verwende Längenangaben oder Prozentwerte. |
| `rotate_to(angle)`, `scale_to(number)` | Rotiert oder skaliert. Eine `Box` rotiert um den Mittelpunkt ihres aufgelösten Layout-Rechtecks. |
| `fill_to(color)` | Ändert die Füllung. |
| `fade_in()`, `fade_out()` | Animiert die Deckkraft. |
| `create()`, `uncreate()` | Zeichnet oder löscht eine Vektor-Kontur. |
| `write()`, `unwrite()` | Zeichnet eine Kontur nach und füllt sie oder löscht sie wieder. |
| `grow_from_center()`, `shrink_to_center()` | Skaliert ein zentriertes, unrotiertes Element mit fester Größe. |
| `expand_x(origin=50%)`, `stretch_x_to(number, origin=50%)` | Deckt ausgehend von einem Ursprung horizontal auf oder skaliert horizontal. |
| `ripple()` | Spielt einen [Druck-Wellen-Effekt](elements/box.md#ripple-effects) auf einer Box ab. Die Standarddauer beträgt `825ms`. |

Verwende `animate(input, to=value, duration=1s)`, um eine [veränderliche Variable](variables.md) zu ändern. Übergib `curve=`, um über [Keyframes](types/curves.md) zu animieren.

## Visuelle Prüfungen

Verwende `assert(inside_canvas(card), at=1s)`, um Elemente außerhalb der Zeichenfläche zu erkennen. Weitere Relationen sind `above`, `below`, `left_of`, `right_of`, `contains`, `overlaps`, `disjoint` und `touches`. Zum Beispiel prüft `always(one.above(two))` die gesamte Animation.
