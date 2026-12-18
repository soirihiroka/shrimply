# Forme e icone

## Tracciati vettoriali

Usa `Path` per disegnare polilinee, archi circolari e forme vettoriali chiuse. Ogni segmento inizia dove è terminato il segmento precedente: `{to = [x, y]}` traccia una linea retta e `{center = [cx, cy], sweep = angle}` descrive un arco attorno a `center` (gli angoli positivi procedono in senso orario; `360deg` disegna un cerchio completo).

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

- I tracciati aperti usano per impostazione predefinita un tratto di `1pt` (`width=1pt`). I tracciati chiusi (`closed=true`) ricollegano il punto finale a `start` e riempiono l'interno, a meno che non imposti esplicitamente uno spessore di tratto `width`.
- `cap` accetta `"butt"` (predefinito), `"round"` o `"square"`; `join` accetta `"round"` (predefinito), `"bevel"` o `"miter"`.
- Su qualsiasi `Path` con tratto, `progress` (`0..1`, predefinito `1`) posiziona la punta avanzata come frazione della lunghezza del tracciato e `span` (`0..1`, predefinito `1`) limita la scia visibile dietro di essa.
- Stilizza i tracciati con [colori o gradienti lineari](../graphics.md) e animali con i [metodi di animazione](../animation.md#animation-methods) come `create()`, `write()` e `transform_to(...)`. Per deformare griglie di coordinate e polilinee tramite una funzione di mappatura 2D, consulta [Griglie e tracciati deformabili](../charts/functions-and-data.md#deformable-grids-and-paths).

## Scie di movimento

`TracedPath(marker, window=850ms)` disegna una scia navigabile che segue l'ultima finestra `window` di `marker.position` (predefinito `1s`). Monta `marker` dopo la scia per disegnarlo sopra:

```ebi-scene
../scenes/traced_path.ebi
```

- Centra il marcatore (`x_align={Align.Center}`, `y_align={Align.Center}`), usa coordinate in punti per `position` e posiziona entrambi gli elementi al livello superiore oppure dentro un unico `Box` a dimensione fissa con `absolute` sul marcatore (mantieni entrambi fuori dagli elenchi `sig` reattivi).
- Aumenta `samples` (predefinito `64`) per curve più strette e personalizza il tratto con `width`, `fill`, `opacity`, `cap` e `join`.

## Icone

Usa `Icon` per renderizzare grafica vettoriale scalabile dai cataloghi di icone inclusi in Ebi, colorata con `fill` o con le [utilità di gradiente](../graphics.md#linear-gradients):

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

| `set` | Catalogo | `variant` |
| --- | --- | --- |
| `"adw"` (predefinito) | Adwaita e GNOME Icon Development Kit | `"symbolic"` (suffisso `-symbolic` facoltativo in `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (predefinito), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (predefinito), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Imposta una sola dimensione (`width` o `height`) per scalare proporzionalmente, oppure entrambe per centrare l'icona in quel riquadro preservando le proporzioni. Puoi anche chiamare `Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
