# Layout

`Box` ist Ebis vielseitiger Layout-Container und abgerundetes Rechteck. Er ordnet Kindelemente per Flexbox-Fluss an, beschneidet und scrollt überlaufende Inhalte und teilt sich Typografie-, Überlauf- und Größen-Utilities mit [Text und Schriftarten](layout/text.md), [Code](code.md) und [Mathematik (TeX)](layout/tex.md).

Für Oberflächenmaterialien (`Material.*`) und GPU-Pixel-`Effect`-Effekte auf Boxen siehe [Materialien und Effekte](graphics/materials-and-effects.md). Um Aktionen nach demselben Flussmodell zeitlich anzuordnen, siehe [Animation](animation.md).

```ebi-demo-open
fn tiles(): List<Element> {
    return [
        <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-purple3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-orange3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-green3/>,
    ]
}

let row_count = 4
let label_height = 15pt
let section_gap = 5pt

fn caption(label: String): Element {
    return <Text text-sm height={label_height} fill="light1">{label}</Text>
}

mut compression = 0
sig row_width = 100% - 42% * compression
sig row_height = 32pt - 6pt * compression
sig column_width = 100% - 18% * compression
sig column_height = row_count * row_height + (row_count - 1) * (label_height + 2 * section_gap)

<Box w-94% h-244 p-10 gap-12 flex-row items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Box w-70% shrink-0 flex-col gap={section_gap}>
        {caption("Fixed gap")}
        <Box width={row_width} height={row_height} p-6 flex-row gap-10 items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space between")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-between items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space around")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-around items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Row growth")}
        <Box width={row_width} height={row_height} p-6 gap-10 flex-row rounded-8 bg-dark3>
            <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>
            <Box basis-48 grow h-full rounded-5 bg-purple3/>
            <Box basis-52 flex_grow={2} h-full rounded-5 bg-orange3/>
            <Box w-26 h-full shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
    <Box grow flex-col gap={section_gap}>
        {caption("Column growth")}
        <Box width={column_width} height={column_height} p-6 gap-6 flex-col items-center rounded-8 bg-dark3>
            <Box w-26 h-18 shrink-0 rounded-5 bg-blue3/>
            <Box w-26 basis-60 grow rounded-5 bg-purple3/>
            <Box w-26 basis-60 flex_grow={2} rounded-5 bg-orange3/>
            <Box w-26 h-18 shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
</Box>

wait(450ms)
animate(compression, to=1, duration=1100ms, ease="smootherstep")
wait(450ms)
animate(compression, to=0, duration=1100ms, ease="smootherstep")
```


## Kindelemente anordnen

Eine einfache `Box` ist transparent, füllt die verfügbare Breite aus und stapelt ihre Kindelemente vertikal. Mit `flex-row` (oder `flex`) wechselst du zum horizontalen Flex-Fluss, mit `flex-col` zum vertikalen Flex-Fluss. Ein Flex-Container ohne explizite Breite schrumpft auf die Größe seines Inhalts; füge `w-full` hinzu, damit er die gesamte Breite des Elternelements einnimmt.

| Utility oder Attribut | Wirkung |
| --- | --- |
| `flex-row` (`flex`), `flex-col` | Horizontale oder vertikale Flex-Richtung (`flex_direction`). |
| `gap-8`, `p-16` | Abstand zwischen Kindelementen (`gap`) oder innerhalb der Box (`padding`). |
| `items-start`, `items-center`, `items-end` | Ausrichtung entlang der Querachse (`align={Align.Center}`). |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Verteilung entlang der Hauptachse (`justify={Justify.SpaceBetween}`). |
| `grow`, `grow-0`, `shrink`, `shrink-0`, `basis-80`, `flex-1`, `flex-none` | Wachsen, Schrumpfen und Ausgangsgröße entlang der Hauptachse (`flex_grow`, `flex_shrink`, `flex_basis`). |
| `flex-wrap` | Bricht Kindelemente auf weitere Zeilen um, wenn der Platz ausgeht (`wrap=true`). |

## Größe, Ausrichtung und Position

```ebi-demo-open
fn tile(width: Length, color: Color): Element {
    return <Box width={width} h-26 shrink-0 rounded-5 fill={color}/>
}

mut wrap_width = 100%

<Box w-94% p-12 gap-7 flex-col items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Text text-sm fill="light1">Fixed, growing, and percentage widths</Text>
    <Box w-full h-42 p-6 gap-6 flex-row rounded-8 bg-dark3>
        <Box w-66 h-full shrink-0 rounded-5 bg-blue4 flex-row items-center justify-center>
            <Text text-sm fill="light1">66pt</Text>
        </Box>
        <Box basis-48 grow h-full rounded-5 bg-purple4 flex-row items-center justify-center>
            <Text text-sm fill="light1">Grow</Text>
        </Box>
        <Box w-28% h-full rounded-5 bg-green5 flex-row items-center justify-center>
            <Text text-sm fill="light1">28%</Text>
        </Box>
    </Box>
    <Text text-sm fill="light1">Wrapping fixed-width tiles</Text>
    <Box width={wrap_width} p-6 gap-6 flex-row flex-wrap rounded-8 bg-dark3>
        {tile(50pt, Color("blue3"))}
        {tile(66pt, Color("purple3"))}
        {tile(42pt, Color("orange3"))}
        {tile(58pt, Color("green3"))}
        {tile(46pt, Color("red3"))}
        {tile(62pt, Color("yellow3"))}
    </Box>
</Box>

wait(600ms)
animate(wrap_width, to=55%, duration=900ms, ease="smootherstep")
wait(600ms)
animate(wrap_width, to=100%, duration=900ms, ease="smootherstep")
```

- `w-240` und `h-100` setzen Größen in Punkten. `w-full` und `h-full` dehnen sich auf `100%` der Inhaltsbox des Elternelements (oder der Zeichenfläche auf oberster Ebene) aus; füge in einer Flex-Zeile `shrink-0` hinzu, um ein Schrumpfen zu verhindern. Prozent-Utilities wie `w-28%` funktionieren ebenfalls direkt an Tags.
- `x_align={Align.Center}` und `y_align={Align.End}` verankern ein Element innerhalb seines Platzes, und `position={[x, y]}` verschiebt es um Längen- oder Prozentwerte.
- `absolute` (`position_mode="absolute"`) legt ein Element über andere, ohne Platz im Fluss des Elternelements zu reservieren (`relative` ist der Standard).
- Rufe `bg(Color("dark5"))` auf (auch mit einer reaktiven `sig`-Farbe), um die Hintergrundfarbe der Szene festzulegen; verwende `bg(Color("transparent"))` für transparentes Compositing über darunterliegenden Spuren in Shrimply.

## Stil-Utilities

XML-Tags akzeptieren kompakte Utility-Attribute, die direkt auf typisierte Elementparameter abgebildet werden. Explizite `name={value}`-Attribute überschreiben immer die Standardwerte der Utilities.

| Kategorie | Utilities | Entspricht |
| --- | --- | --- |
| Oberflächen-Presets | `card`, `raised`, `pill`, `suggested`, `destructive` | Vorkonfigurierte Werte für `radius`, `fill` und `padding` (`card` = 12pt Radius/Innenabstand auf `card_bg_dark`; `pill` = voller Radius + 8pt Innenabstand). |
| Eckenradius | `rounded-none`, `rounded-sm` (4pt), `rounded` (8pt), `rounded-lg` (12pt), `rounded-xl` (18pt), `rounded-full`, `rounded-N` | `radius` in Punkten (oder `"full"`). Kombiniere dies mit `corner_style="continuous"` auf `Box` für Squircle-Ecken. |
| Füllung und Verläufe | `bg-COLOR`, `bg-linear-to-{t,tr,r,br,b,bl,l,tl}` + `from-*` / `via-*` / `to-*` | Einfarbige `fill` oder `LinearGradient`; siehe [Farben und Verläufe](graphics.md#linear-gradients). |
| Rahmen | `border` (1pt), `border-N`, `border-COLOR` | `border_width` in Punkten und `border_color`. |
| Größe und Abstände | `w-N`, `w-N%`, `w-full`, `h-N`, `h-N%`, `h-full`, `basis-N`, `p-N`, `gap-N` | `width`, `height`, `flex_basis`, `padding` und `gap`. |
| Typografie | `text-sm` (12pt), `text-base` (16pt), `text-lg` (20pt), `text-xl` (24pt), `title` (32pt), `text-COLOR` | `font_size` und Text-`fill`; siehe [Text und Schriftarten](layout/text.md). |
| Umbruch und Überlauf | `whitespace-*`, `wrap-*`, `overflow-*`, `overflow-x-*`, `overflow-y-*` | Regeln für Textumbruch und Scroll-Beschneidung. |

## Überlauf und Scrollen

Setze `overflow` (oder `overflow_x` und `overflow_y`) auf einer `Box`, um Kindelemente zu beschneiden und Scroll-Offsets zu animieren:

- `"auto"`: zeigt eine Bildlaufleiste an, sobald Inhalt überläuft
- `"scroll"`: zeigt immer eine Bildlaufleiste an
- `"hidden"`: beschneidet den Inhalt und scrollt programmatisch ohne Bildlaufleiste
- `"visible"`: erlaubt Kindelementen, über die Box hinauszuragen (beide Achsen müssen `"visible"` sein)

```ebi-demo-open
fn Row(label: String, color: String): Element {
    return <Box shrink-0 p-12 rounded-lg fill={Color(color)}>
        <Text text-lg>{label}</Text>
    </Box>
}

let viewport = <Box w-54% h-52% flex-col p-10 gap-8 rounded-xl bg-card_bg_dark
    overflow-y-auto x_align={Align.Center} y_align={Align.Center}>
    {Row("01 · Start", "blue4")}
    {Row("02 · Keep going", "purple4")}
    {Row("03 · Almost there", "green5")}
    {Row("04 · End", "orange5")}
</Box>
viewport
wait(400ms)
viewport.scroll_to(y=100%, duration=1.3s, ease="smootherstep")
wait(400ms)
viewport.scroll_to(y=0%, duration=1.3s, ease="smootherstep")
```

```ebi-signature
view.scroll_to(
    to?: List<Length, 2> | List<Percent, 2>,
    x?: Length | Percent, y?: Length | Percent,
    line?: Number, range?: CodeRange,
    align: "nearest" | "start" | "center" | "end" = "nearest",
    duration: Duration = 300ms, ease: Easing = "spring"
): Animation
```

Übergib `to` für beide Achsen, `x` oder `y` für eine einzelne Achse oder `line` / `range` bei einem [Code](code.md)-Block (1-basierte Zeilennummern). Binde `scroll={offset}` an mehrere Ansichten und animiere `offset` mit `animate(...)`, um sie synchron zu scrollen.

## Verankerungen und Layout-Abfragen

Verwende `Attach`, um einen Hinweis, ein Badge oder ein Label an einem anderen Element verankert zu halten, während es sich bewegt, seine Größe ändert oder sich dreht:

```ebi-signature
Attach(
    target: Element,
    child: Element,
    at: List<Percent, 2> = [50%, 50%],
    origin: List<Percent, 2> = [50%, 50%],
    offset: List<Length, 2> = [0pt, 0pt]
): Element
```

`Attach(card, badge, at=[50%, 0%], origin=[50%, 100%], offset=[0pt, -6pt])` platziert die untere Mitte von `badge` 6 Punkte über der oberen Mitte von `card` anhand der achsenparallelen Begrenzung nach Layout und Rotation (ohne überlaufende Kindelemente) und hängt beide Elemente ein. Belasse `child.position` bei Null und animiere `offset` für relative Bewegungen. Für eine Live-Demo, die `Attach` mit einer schwenkenden 2D-Kamera kombiniert, siehe [2D- und 3D-Szenen](elements/scenes.md#2d-scenes-and-cameras).

Um die statische anfängliche Layout-Geometrie vor dem Einhängen zu prüfen (ohne Animationsspuren):

| Funktion | Rückgabewert |
| --- | --- |
| `element_bounds(item, within=group)` | `{min, max}`-Punkte relativ zur Mitte der Zeichenfläche. |
| `element_anchor(item, at=[50%, 50%], within=group)` | Punkt an einem prozentualen Anker auf der Begrenzung von `item`. |
| `local_to_world(item, point, within=group)` | Wandelt lokale Koordinaten von `item` (Ursprung oben links bei `Box`) in Koordinaten der Zeichenfläche um. |
| `world_to_local(item, point, within=group)` | Umgekehrte Abbildung von Koordinaten der Zeichenfläche in lokale Koordinaten von `item`. |

Wird `within` weggelassen, wird `item` isoliert angeordnet.
