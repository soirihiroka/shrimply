# Formen und Icons

## Vektorpfade

Verwende `Path`, um Polylinien, Kreisbögen und geschlossene Vektorformen zu zeichnen. Jedes Segment beginnt dort, wo das vorherige Segment endete: `{to = [x, y]}` zeichnet eine gerade Linie, und `{center = [cx, cy], sweep = angle}` zieht einen Bogen um `center` (positive Winkel verlaufen im Uhrzeigersinn; `360deg` zeichnet einen Vollkreis).

```ebi-demo-open
mut turn = 0.25

let ribbon = Path(
    position = [-145pt, 0pt],
    start = [-38pt, 34pt],
    segments = [
        { to = [-38pt, -12pt] },
        { center = [-19pt, -12pt], sweep = 180deg },
        { to = [0pt, 12pt] },
        { center = [19pt, 12pt], sweep = -180deg },
        { to = [38pt, -34pt] },
    ],
    width = 6pt,
    cap = "round",
    fill = LinearGradient(
        angle = 35deg,
        stops = [{ offset = 0, color = Color("blue2") }, { offset = 1, color = Color("green2") }]
    )
)

let arch = Path(
    position = [0pt, 0pt],
    start = [-32pt, 34pt],
    segments = [
        { to = [-32pt, -2pt] },
        { center = [0pt, -2pt], sweep = 180deg },
        { to = [32pt, 34pt] },
    ],
    closed = true,
    fill = LinearGradient(
        angle = 135deg,
        stops = [{ offset = 0, color = Color("purple2") }, { offset = 1, color = Color("purple4") }]
    )
)

let track = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }],
    closed = true,
    width = 6pt,
    fill = Color("dark2")
)
let sweep = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }, { center = [0pt, 0pt], sweep = 120deg }],
    width = 6pt,
    cap = "round",
    progress = turn,
    span = 0.25,
    fill = Color("orange3")
)

arch
track
sweep
<Animation>
    <Animation flow="sequence">
        {ribbon.create(duration = 1s)}
        {wait(400ms)}
        {ribbon.uncreate(duration = 1s)}
    </Animation>
    <Animation flow="sequence">
        {arch.scale_to(1.12, duration = 1.2s, ease = "smootherstep")}
        {arch.scale_to(1, duration = 1.2s, ease = "smootherstep")}
    </Animation>
    {animate(turn, to = 1, duration = 2.4s, ease = "linear")}
</Animation>
```

- Offene Pfade verwenden standardmäßig eine `1pt`-Kontur (`width=1pt`). Geschlossene Pfade (`closed=true`) verbinden den letzten Punkt wieder mit `start` und füllen ihr Inneres, sofern keine explizite Konturstärke `width` gesetzt wird.
- `cap` akzeptiert `"butt"` (Standard), `"round"` oder `"square"`; `join` akzeptiert `"round"` (Standard), `"bevel"` oder `"miter"`.
- Bei jedem konturierten `Path` positioniert `progress` (`0..1`, Standard `1`) die vordere Spitze als Anteil der Pfadlänge, und `span` (`0..1`, Standard `1`) begrenzt die sichtbare Spur dahinter.
- Gestalte Pfade mit [Farben oder linearen Verläufen](../graphics.md) und animiere sie mit [Animationsmethoden](../animation.md#animation-methods) wie `create()`, `write()` und `transform_to(...)`. Um Koordinatengitter und Polylinien mit einer 2D-Abbildungsfunktion zu verzerren, siehe [Verformbare Gitter und Pfade](../charts/functions-and-data.md#deformable-grids-and-paths).

## Bewegungsspuren

`TracedPath(marker, window=850ms)` zeichnet eine direkt ansteuerbare Spur, die dem letzten Zeitraum `window` von `marker.position` folgt (Standard `1s`). Binde `marker` nach der Spur ein, damit er darüber gezeichnet wird:

```ebi-scene
../scenes/traced_path.ebi
```

- Zentriere den Marker (`x_align={Align.Center}`, `y_align={Align.Center}`), verwende Punktkoordinaten für `position` und platziere beide Elemente auf oberster Ebene oder gemeinsam in einer `Box` fester Größe mit `absolute` auf dem Marker (halte beide außerhalb reaktiver `sig`-Listen).
- Erhöhe `samples` (Standard `64`) für engere Kurven und gestalte die Kontur mit `width`, `fill`, `opacity`, `cap` und `join`.

## Icons

Verwende `Icon`, um skalierbare Vektorgrafiken aus Ebis mitgelieferten Icon-Katalogen darzustellen, eingefärbt mit `fill` oder [Verlaufs-Utilities](../graphics.md#linear-gradients):

```ebi-demo-open
mut folder_size = 56pt

let folder = <Icon
    name="document-open-symbolic"
    set="adw"
    width={folder_size}
    fill="blue2"
    position={[-135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let mail = <Icon
    name="mail"
    set="fluent"
    variant="filled"
    w-56
    fill="light1"
    position={[0pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let star = <Icon
    name="star"
    set="material"
    variant="rounded"
    w-60
    bg-linear-to-br
    from-yellow1
    to-orange3
    position={[135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>

folder
mail
star

<Animation>
    <Animation flow="sequence">
        <Animation>
            {folder.shift([0pt, -28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(-14deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 84pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
        {wait(200ms)}
        <Animation>
            {folder.shift([0pt, 28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(0deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 56pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
    </Animation>
    <Animation flow="sequence" padding_start={250ms}>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 450ms, ease = "smootherstep")}
            {mail.scale_to(0.85, duration = 450ms, ease = "smootherstep")}
        </Animation>
        <Animation>
            {mail.shift([0pt, -48pt], duration = 650ms, ease = "spring")}
            {mail.scale_to(1.32, duration = 650ms, ease = "spring")}
            {mail.fill_to(Color("green2"), duration = 650ms)}
        </Animation>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 550ms, ease = "smootherstep")}
            {mail.scale_to(1, duration = 550ms, ease = "smootherstep")}
            {mail.fill_to(Color("light1"), duration = 550ms)}
        </Animation>
    </Animation>
    <Animation padding_start={450ms}>
        <Animation flow="sequence">
            <Animation>
                {star.shift([0pt, -26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1.4, duration = 750ms, ease = "smootherstep")}
            </Animation>
            <Animation>
                {star.shift([0pt, 26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1, duration = 750ms, ease = "smootherstep")}
            </Animation>
        </Animation>
        {star.rotate_to(360deg, duration = 1.5s, ease = "smootherstep")}
    </Animation>
</Animation>
```

| `set` | Katalog | `variant` |
| --- | --- | --- |
| `"adw"` (Standard) | Adwaita und GNOME Icon Development Kit | `"symbolic"` (optionales Suffix `-symbolic` bei `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (Standard), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (Standard), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Setze eine Dimension (`width` oder `height`), um proportional zu skalieren, oder beide, um das Icon unter Beibehaltung des Seitenverhältnisses in diesem Rahmen zu zentrieren. Du kannst auch `Icon("search", set="material", width=24pt, fill=Color("blue2"))` aufrufen.
