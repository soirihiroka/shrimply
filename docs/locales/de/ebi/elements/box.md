# Box und Layout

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

Wenn die Boxen ihre Größe ändern, hält `gap-10` die Kacheln der ersten Zeile
10 Punkte auseinander. `justify-between` verteilt den verfügbaren Platz zwischen
den Kacheln. Bei `justify-around` sind die äußeren Abstände halb so breit wie
die Abstände zwischen den Kacheln.

In den Wachstumsbeispielen behalten die blauen und grünen Kacheln ihre Größe
entlang der Hauptachse mit `shrink-0`. Die violetten und orangefarbenen Kacheln
starten mit ihren `basis-*`-Größen und schrumpfen, wenn der Platz knapp wird.
Wenn Platz zum Wachsen vorhanden ist, nimmt Orange doppelt so viel zusätzlichen
Platz ein wie Violett. Das verändert die Breiten in der Zeile und die Höhen in
der Spalte.

Verwende [Animation](../animation.md), um festzulegen, wann Aktionen abgespielt werden.
Die Abstände (`gap`) und Innenabstände (`padding`) verwenden dort Zeitdauern.

## Kindelemente anordnen

Eine `Box` ist standardmäßig transparent und stapelt ihre Kindelemente vertikal.
Eine einfache `Box` füllt die verfügbare Breite aus und richtet ihre Höhe nach
ihren Kindelementen. Verwende `flex-row` für einen horizontalen Fluss oder
`flex-col` für einen vertikalen Flex-Fluss. Eine Flex-Box ohne Breitenangabe
passt sich innerhalb der verfügbaren Breite an ihren Inhalt an. Füge `w-full`
hinzu, um diesen Raum vollständig auszufüllen.

| Nützliche Attribute | Wirkung |
| --- | --- |
| `gap-8`, `p-16` | Abstand zwischen Kindelementen oder um den Inhalt herum hinzufügen. |
| `items-start`, `items-center`, `items-end` | Kindelemente quer zur Flussrichtung ausrichten. |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Kindelemente entlang der Flussrichtung verteilen. |
| `grow`, `shrink`, `basis-80` | Steuern, wie ein Kindelement den verfügbaren Platz nutzt. |
| `flex-wrap` | Eine neue Zeile oder Spalte beginnen, wenn den Kindelementen der Platz ausgeht. |

## Größe und Platzierung von Elementen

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

Die erste Kachel behält ihre Breite von 66 Punkten. Die zweite startet bei einer
Basis von 48 Punkten und wächst in den freien Platz hinein. Die dritte startet
bei 28 % der Inhaltsbreite der Zeile. In der zweiten Zeile verschiebt `flex-wrap`
Kacheln in neue Zeilen, wenn der Container schmaler wird.

Verwende `w-240` oder `h-100`, um eine Größe in Punkten festzulegen. Wie bei
Tailwind ist `w-full` eine Kurzform für `width={100%}`. Es nutzt die Inhaltsbreite
des Elternelements abzüglich des Innenabstands oder die Canvas-Breite bei einem
Element auf oberster Ebene. In einer Flex-Zeile kann es schrumpfen, um sich den
Platz mit Geschwisterelementen zu teilen. Verwende `shrink-0`, wenn das Element
seine volle Breite behalten muss.

Verwende `width={60%}` für andere Prozentwerte oder `h-full`, um eine festgelegte
Höhe des Elternelements auszufüllen. Explizite Attribute überschreiben Utility-Klassen.

Verwende `x_align={Align.Center}` oder `y_align={Align.End}`, um das Element selbst
auszurichten. `position={[x, y]}` versetzt es. Ein Kindelement mit `absolute`
kann Geschwisterelemente überlagern, ohne Platz im Fluss zu beanspruchen. Für
eine beschnittene, scrollbare Box siehe [Scrollen](#scrolling).

## Oberflächenmaterialien

Eine `Box` akzeptiert neben ihren üblichen Layout-Attributen auch ein `material`.
`corner_style="continuous"` macht den Übergang von jeder geraden Kante in die
Ecke weicher.

```ebi-demo-open
fn<sig> sheen(ctx: ShaderContext, sig sweep: Number, shade: Color, shine: Color): Color {
    let light = max(0, 1 - 4 * abs(ctx.u - 0.45 * ctx.v - sweep))
    return Rgb(
        lerp(shade.to_rgb().red, shine.to_rgb().red, light),
        lerp(shade.to_rgb().green, shine.to_rgb().green, light),
        lerp(shade.to_rgb().blue, shine.to_rgb().blue, light),
    )
}

mut progress = 0.12
sig sweep = -0.42 + 1.46 * progress
let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("yellow1").alpha(24%))
let press_example = <Box w-full h-108 rounded-18 corner_style="continuous" fill="purple5"/>
let highlight = sheen(sweep = sweep, shade = Color("dark4"), shine = Color("blue1"))

<Box w-full h-full p-14 gap-10 flex-row items-center fill="dark4">
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Glass</Text>
        <Box w-full h-108 rounded-14 flex-row items-center justify-center fill="dark3" overflow="hidden">
            <Box absolute w-full h-full p-6 gap-5 flex-row>
                <Box flex-1 h-full rounded-3 fill="orange1"/>
                <Box flex-1 h-full rounded-3 fill="blue2"/>
                <Box flex-1 h-full rounded-3 fill="green1"/>
                <Box flex-1 h-full rounded-3 fill="purple2"/>
                <Box flex-1 h-full rounded-3 fill="yellow1"/>
            </Box>
            <Box w-76% h-66% rounded-18 corner_style="continuous" material={glass}/>
        </Box>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Press ripple</Text>
        {press_example}
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader = highlight)}/>
    </Box>
</Box>

<Animation flow="parallel">
    {press_example.ripple(tint = Color("purple1").alpha(85%), origin = [0.27, 0.58], grain = 0.65)}
    {animate(progress, to = 1, duration = 1.8s, ease = "linear")}
</Animation>
wait(350ms)
```

- `Material.glass` tastet vorherige Zeichnungen in derselben Ebene ab. Es bricht
  den Hintergrund und zeichnet ihn weich. Der beleuchtete Rand und die dunklere
  Fase reagieren auf die Helligkeit des getönten Hintergrunds. Setze `blur` auf
  die Gaußsche Standardabweichung in Punkten und `refraction` auf die maximale
  Brechung in Punkten. Ändere den Alpha-Wert der Tönung, um die Stärke anzupassen.
- `Material.shader` führt eine GPU-Funktion direkt auf der Oberfläche der Box aus.
  Ein gebundenes `sig`-Argument aktualisiert den Shader, sobald sich das Signal
  ändert. Siehe [GPU-Funktionen](../functions.md#gpu-functions) für die Felder
  von `ShaderContext`.

### Papier

`Material.paper` zeigt feine Fasern und leichtes Verlaufsrauschen auf einem
glatten Blatt. Setze `color` für den Grundton des Blatts, `grain` von 0 bis 1
für die Texturstärke und `scale` von 0,01 bis 100 für die Größe der Textur.
Die Oberfläche bewegt und dreht sich mit ihrer Box.

Setze `seed` auf eine ganze Zahl für ein reproduzierbares Muster. Gebrochene
Seed-Werte mischen benachbarte Muster. Das blaue Papier unten animiert `seed`
von 0 auf 2 und zurück.

```ebi-demo-open
let white = Material.paper()
let blue = Color("blue1")
mut seed = 0
sig blue_paper = Material.paper(color = blue, seed = seed)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Paper</Text>
        <Box w-full h-144 rounded-4 material={white}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Blue paper</Text>
        <Box w-full h-144 rounded-4 material={blue_paper}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-144 rounded-4 material={Material.eggshell(color = blue)}/>
    </Box>
</Box>

animate(seed, to = 2, duration = 3s, ease = "linear")
animate(seed, to = 0, duration = 3s, ease = "linear")
```

### Eierschale

`Material.eggshell` verleiht der Oberfläche ein feines, genarbtes Finish mit
sanften Tonwertvariationen unter der Körnung. Das rechte Farbfeld verwendet
dasselbe Blau wie das Papier daneben. Eggshell akzeptiert dieselben Parameter
`color`, `grain` und `scale`.

### Marmor

`Material.marble` zeichnet sanft geäderten Stein. `color` und `vein` verwenden
standardmäßig Adwaita `light1` und `light5`. `contrast` legt die Stärke der
Adern von 0 bis 1 fest und hat den Standardwert 0,35. `scale` bestimmt die
Mustergröße von 0,01 bis 100, wobei größere Werte breitere Abstände ergeben.
Die Adern bleiben fest mit der Box verbunden, wenn sie bewegt oder gedreht wird.

```ebi-demo-open
let cool = Material.marble(color = Color("blue1"), vein = Color("blue5"), contrast = 0.65)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-128 rounded-8 material={Material.marble()}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Blue marble</Text>
        <Box w-full h-128 rounded-8 material={cool}/>
    </Box>
</Box>
```

### Schraffuren

`Material.hatches` zeichnet überlappende Bündel feiner Tuschestriche über die
Füllung der Box. Standardmäßig werden 50 Striche pro 100 Punkte gezeichnet,
jeweils 0,45 Punkte breit, in variierenden Richtungen um `45deg`. Ändere
`density`, um den Abstand anzupassen, `width` für die Strichstärke und `length`,
um die Bündel zu skalieren. `roughness` variiert die Strichrichtungen von 0 bis 1.
Setze `crosshatch = false` für nur eine Richtungsgruppe.

```ebi-demo-open
let ink = Color("dark4").alpha(72%)
<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-128 rounded-8 fill="light2" material={Material.hatches(color = ink)}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">One main angle</Text>
        <Box w-full h-128 rounded-8 fill="light2"
            material={Material.hatches(color = ink, crosshatch = false)}/>
    </Box>
</Box>
```

## Welleneffekte

`box.ripple()` spielt eine vorübergehende Druckwelle über einer Box ab. Sie
beginnt bei `origin`, das standardmäßig in der Mitte liegt. Verwende `[0, 0]`
für oben links oder `[1, 1]` für unten rechts. Setze `tint`, um die Farbe zu
ändern, und `grain=0`, um das Funkeln am Rand zu entfernen.

Standardmäßig dauert der Effekt `825ms` mit dem `fast_out_slow_in`-Druckverlauf
von Android und einem linearen Ausklingen. Setze `duration`, um beide Phasen zu
skalieren, oder gib `ease` an, um die Welle über den gesamten Effekt hinweg zu
steuern. Das Easing kann ein Name wie `"linear"` sein oder eine skalare
[Kurve](../types/curves.md), die normierte Zeit auf den Wellenfortschritt von 0
bis 1 abbildet.

## Scrollen

Setze `overflow` (oder `overflow_x` und `overflow_y`) bei einer `Box`, um
Kindelemente abzuschneiden und die Scroll-Position zu animieren:

- `"auto"` — zeigt eine Bildlaufleiste an, wenn der Inhalt überläuft
- `"scroll"` — zeigt immer eine Bildlaufleiste an
- `"hidden"` — schneidet den Inhalt ab und scrollt programmatisch
- `"visible"` — erlaubt Kindelementen, über die Box hinauszuragen (beide Achsen müssen `"visible"` sein)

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

Verwende `to` für beide Achsen, `x` oder `y` für eine einzelne Achse oder `line` / `range`
mit [Code](../code.md) (Zeilennummern beginnen bei 1). Setze `scroll={offset}` bei
mehreren Ansichten und animiere `offset` mit `animate(...)`, um sie synchron zu
scrollen.
