# Boîte et mise en page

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

À mesure que les boîtes se redimensionnent, `gap-10` maintient les tuiles de la première ligne à 10 points d’écart.
`justify-between` répartit l’espace disponible entre les tuiles. Avec
`justify-around`, les espacements extérieurs sont deux fois moins larges que les espacements entre les tuiles.

Dans les exemples d’expansion, les tuiles bleue et verte conservent leur taille sur l’axe principal avec
`shrink-0`. Les tuiles violette et orange partent de leurs tailles `basis-*` et
rétrécissent lorsque l’espace vient à manquer. Lorsqu’il y a de la place pour grandir, l’orange prend deux fois plus
d’espace supplémentaire que la violette. Cela modifie les largeurs dans la ligne et les hauteurs dans la colonne.

Utilisez [Animation](../animation.md) pour planifier le moment où les actions se jouent. Son espacement et son remplissage utilisent des durées.

## Organiser les enfants

Une `Box` est transparente par défaut et empile ses enfants verticalement. Une `Box` simple remplit la largeur disponible et adopte la hauteur de ses enfants. Utilisez `flex-row` pour un flux horizontal ou `flex-col` pour un flux flex vertical. Une boîte flex sans largeur définie s’ajuste à son contenu dans la limite de la largeur disponible. Ajoutez `w-full` pour remplir cet espace.

| Attributs utiles | Effet |
| --- | --- |
| `gap-8`, `p-16` | Ajoutent un espacement entre les enfants ou autour du contenu. |
| `items-start`, `items-center`, `items-end` | Alignent les enfants perpendiculairement au flux. |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Répartissent les enfants le long du flux. |
| `grow`, `shrink`, `basis-80` | Contrôlent la manière dont un enfant utilise l’espace disponible. |
| `flex-wrap` | Commencent une nouvelle ligne ou colonne lorsque les enfants manquent d’espace. |

## Dimensionner et placer les éléments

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

La première tuile conserve sa largeur de 66 points. La deuxième part d’une base de 48 points et s’étend dans l’espace disponible. La troisième commence à 28 % de la largeur du contenu de la ligne. Dans la deuxième ligne, `flex-wrap` déplace les tuiles vers de nouvelles lignes à mesure que le conteneur rétrécit.

Utilisez `w-240` ou `h-100` pour définir une taille en points. Comme dans Tailwind, `w-full` est un raccourci pour `width={100%}`. Il utilise la largeur du contenu du parent après le remplissage, ou la largeur du canevas pour un élément de premier niveau. Dans une ligne flex, il peut rétrécir pour partager l’espace avec ses frères. Utilisez `shrink-0` lorsque l’élément doit conserver toute sa largeur.

Utilisez `width={60%}` pour d’autres pourcentages ou `h-full` pour remplir la hauteur définie d’un parent. Les attributs explicites remplacent les classes utilitaires.

Utilisez `x_align={Align.Center}` ou `y_align={Align.End}` pour aligner l’élément lui-même. `position={[x, y]}` le décale. Un enfant avec `absolute` peut se superposer à ses frères sans occuper d’espace dans le flux. Pour une boîte rognée et défilante, voir [Défilement](#scrolling).

## Matériaux de surface

Une `Box` accepte un `material` en plus de ses attributs de mise en page habituels.
`corner_style="continuous"` adoucit la transition entre chaque bord droit
et le coin.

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

- `Material.glass` échantillonne le dessin précédent dans le même calque. Il réfracte
  et floute l’arrière-plan. Le bord éclairé et le biseau plus sombre réagissent à la
  luminosité de l’arrière-plan teinté. Définissez `blur` sur l’écart-type gaussien
  en points, et `refraction` sur la courbure maximale en points.
  Modifiez l’alpha de la teinte pour ajuster son intensité.
- `Material.shader` exécute une fonction GPU directement sur la surface de la boîte.
  Un argument `sig` lié met à jour le shader lorsque le signal change.
  Voir [fonctions GPU](../functions.md#gpu-functions) pour les champs de `ShaderContext`.

### Papier

`Material.paper` affiche de fines fibres et un léger bruit de dégradé sur une feuille
lisse. Définissez `color` pour la teinte de base de la feuille, `grain` de 0 à 1 pour
l’intensité de la texture, et `scale` de 0.01 à 100 pour dimensionner la texture. Le
fini se déplace et pivote avec sa boîte.

Définissez `seed` sur un nombre entier pour obtenir un motif reproductible. Les graines fractionnaires
mélangent les motifs voisins. Le papier bleu ci-dessous anime `seed` de 0
à 2, puis en sens inverse.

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

### Coquille d’œuf

`Material.eggshell` confère à la surface un fini fin et granulé avec de subtiles variations
tonales sous les grains. L’échantillon de droite utilise le même bleu que le
papier à côté. Eggshell accepte les mêmes contrôles `color`, `grain` et `scale`.

### Marbre

`Material.marble` dessine une pierre doucement veinée. `color` et `vein` prennent par défaut
les valeurs Adwaita `light1` et `light5`. `contrast` règle l’intensité des veines de 0 à 1 et
vaut 0.35 par défaut. `scale` définit la taille du motif de 0.01 à 100, des
valeurs plus élevées donnant un espacement plus large. Les veines restent solidaires de la boîte lorsqu’elle
se déplace ou pivote.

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

### Hachures

`Material.hatches` dessine des faisceaux superposés de fins traits d’encre par-dessus le
remplissage de la boîte. Par défaut, il place 50 traits pour 100 points, chacun d’une largeur de
0.45 point, dans des directions variables autour de `45deg`. Modifiez `density` pour ajuster
l’espacement, `width` pour ajuster l’épaisseur et `length` pour mettre à l’échelle les
faisceaux. `roughness` fait varier la direction des traits de 0 à 1. Définissez
`crosshatch = false` pour n’avoir qu’un seul jeu de directions.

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

## Effets d’ondulation

`box.ripple()` joue une onde de pression transitoire sur une boîte. Elle part de
`origin`, qui correspond au centre par défaut. Utilisez `[0, 0]` pour le coin supérieur gauche
ou `[1, 1]` pour le coin inférieur droit. Définissez `tint` pour changer la couleur et
`grain=0` pour supprimer les scintillements sur les bords.

Par défaut, l’effet dure `825ms` avec une pression `fast_out_slow_in` d’Android
et un relâchement linéaire. Définissez `duration` pour mettre à l’échelle les deux phases, ou fournissez
`ease` pour contrôler l’onde sur toute la durée de l’effet. La fonction d’accélération peut être un
nom tel que `"linear"` ou une [courbe](../types/curves.md) scalaire qui associe
le temps normalisé à la progression de l’onde de 0 à 1.

## Défilement

Définissez `overflow` (ou `overflow_x` et `overflow_y`) sur une `Box` pour rogner les enfants
et animer la position de défilement :

- `"auto"` — afficher une barre de défilement lorsque le contenu déborde
- `"scroll"` — toujours afficher une barre de défilement
- `"hidden"` — rogner le contenu et faire défiler par programmation
- `"visible"` — autoriser les enfants à dépasser de la boîte (les deux axes doivent être définis sur `"visible"`)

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

Utilisez `to` pour les deux axes, `x` ou `y` pour un seul axe, ou `line` / `range` avec
[Code](../code.md) (les numéros de ligne commencent à 1). Définissez `scroll={offset}` sur
plusieurs vues et animez `offset` avec `animate(...)` pour les faire défiler de manière synchronisée.
