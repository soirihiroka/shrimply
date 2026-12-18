# Formes et icônes

## Tracés vectoriels

Utilisez `Path` pour dessiner des polylignes, des arcs de cercle et des formes vectorielles fermées. Chaque segment commence là où le précédent s’est terminé : `{to = [x, y]}` trace une ligne droite et `{center = [cx, cy], sweep = angle}` balaye un arc autour de `center` (les angles positifs tournent dans le sens horaire ; `360deg` trace un cercle complet).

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

- Les tracés ouverts utilisent par défaut un contour de `1pt` (`width=1pt`). Les tracés fermés (`closed=true`) relient le point final à `start` et remplissent leur intérieur, sauf si vous définissez une largeur de contour `width` explicite.
- `cap` accepte `"butt"` (par défaut), `"round"` ou `"square"` ; `join` accepte `"round"` (par défaut), `"bevel"` ou `"miter"`.
- Sur tout `Path` avec contour, `progress` (`0..1`, par défaut `1`) positionne l’extrémité de tête en fraction de la longueur du tracé et `span` (`0..1`, par défaut `1`) limite la traînée visible derrière elle.
- Stylisez les tracés avec des [couleurs ou dégradés linéaires](../graphics.md) et animez-les avec les [méthodes d’animation](../animation.md#animation-methods) telles que `create()`, `write()` et `transform_to(...)`. Pour déformer des grilles de coordonnées et des polylignes à l’aide d’une fonction de transformation 2D, consultez [Grilles et tracés déformables](../charts/functions-and-data.md#deformable-grids-and-paths).

## Traînées de mouvement

`TracedPath(marker, window=850ms)` dessine une traînée explorable suivant la dernière fenêtre `window` de `marker.position` (par défaut `1s`). Montez `marker` après la traînée pour le dessiner au-dessus :

```ebi-scene
../scenes/traced_path.ebi
```

- Centrez le marqueur (`x_align={Align.Center}`, `y_align={Align.Center}`), utilisez des coordonnées en points pour `position` et placez les deux éléments au niveau racine ou dans un même `Box` de taille fixe avec `absolute` sur le marqueur (gardez les deux hors des listes `sig` réactives).
- Augmentez `samples` (par défaut `64`) pour des courbes plus serrées et stylisez le trait avec `width`, `fill`, `opacity`, `cap` et `join`.

## Icônes

Utilisez `Icon` pour afficher des illustrations vectorielles redimensionnables issues des catalogues d’icônes intégrés d’Ebi, colorées avec `fill` ou les [utilitaires de dégradé](../graphics.md#linear-gradients) :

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

| `set` | Catalogue | `variant` |
| --- | --- | --- |
| `"adw"` (par défaut) | Adwaita et GNOME Icon Development Kit | `"symbolic"` (suffixe `-symbolic` facultatif sur `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (par défaut), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (par défaut), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Définissez une dimension (`width` ou `height`) pour redimensionner proportionnellement, ou les deux pour centrer l’icône dans cette boîte tout en conservant son rapport d’aspect. Vous pouvez également appeler `Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
