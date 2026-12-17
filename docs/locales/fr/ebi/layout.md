# Mise en page

`Box` est le conteneur de mise en page polyvalent et le rectangle arrondi d’Ebi. Il dispose les éléments enfants selon un flux flexbox, découpe et fait défiler le contenu qui déborde, et partage les utilitaires de typographie, de débordement et de dimensionnement avec [Texte et polices](layout/text.md), [Code](code.md) et [Mathématiques (TeX)](layout/tex.md).

Pour les finitions de surface (`Material.*`) et les effets de pixels GPU (`Effect`) sur les boîtes, consultez [Matériaux et effets](graphics/materials-and-effects.md). Pour agencer des actions dans le temps selon le même modèle de flux, consultez [Animation](animation.md).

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


## Organiser les enfants

Un simple `Box` est transparent, occupe toute la largeur disponible et empile ses enfants verticalement. L’ajout de `flex-row` (ou `flex`) bascule en flux flex horizontal, et `flex-col` en flux flex vertical. Un conteneur flex sans largeur explicite se rétracte pour s’ajuster à son contenu ; ajoutez `w-full` lorsqu’il doit s’étendre sur toute la largeur du parent.

| Utilitaire ou attribut | Effet |
| --- | --- |
| `flex-row` (`flex`), `flex-col` | Direction flex horizontale ou verticale (`flex_direction`). |
| `gap-8`, `p-16` | Espace entre les enfants (`gap`) ou à l’intérieur de la boîte (`padding`). |
| `items-start`, `items-center`, `items-end` | Alignement sur l’axe transversal (`align={Align.Center}`). |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Répartition sur l’axe principal (`justify={Justify.SpaceBetween}`). |
| `grow`, `grow-0`, `shrink`, `shrink-0`, `basis-80`, `flex-1`, `flex-none` | Croissance, rétrécissement et taille initiale sur l’axe principal (`flex_grow`, `flex_shrink`, `flex_basis`). |
| `flex-wrap` | Passe les enfants sur des lignes supplémentaires lorsque l’espace manque (`wrap=true`). |

## Dimensionner, aligner et positionner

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

- `w-240` et `h-100` définissent des dimensions en points. `w-full` et `h-full` s’étendent à `100%` de la boîte de contenu du parent (ou du canevas au premier niveau) ; ajoutez `shrink-0` dans une ligne flex pour empêcher le rétrécissement. Les utilitaires en pourcentage tels que `w-28%` fonctionnent également directement sur les balises.
- `x_align={Align.Center}` et `y_align={Align.End}` ancrent un élément dans son emplacement, et `position={[x, y]}` le décale en longueurs ou en pourcentages.
- `absolute` (`position_mode="absolute"`) superpose un élément sans réserver d’espace dans le flux du parent (`relative` par défaut).
- Appelez `bg(Color("dark5"))` (y compris avec une couleur réactive `sig`) pour définir la couleur d’arrière-plan de la scène ; utilisez `bg(Color("transparent"))` pour une composition transparente au-dessus des pistes inférieures dans Shrimply.

## Utilitaires de style

Les balises XML acceptent des attributs utilitaires concis qui se traduisent directement en paramètres d’élément typés. Les attributs explicites `name={value}` prévalent toujours sur les valeurs par défaut des utilitaires.

| Catégorie | Utilitaires | Correspond à |
| --- | --- | --- |
| Préréglages de surface | `card`, `raised`, `pill`, `suggested`, `destructive` | `radius`, `fill` et `padding` préconfigurés (`card` = rayon/marge interne de 12pt sur `card_bg_dark` ; `pill` = rayon complet + marge interne de 8pt). |
| Rayon d’angle | `rounded-none`, `rounded-sm` (4pt), `rounded` (8pt), `rounded-lg` (12pt), `rounded-xl` (18pt), `rounded-full`, `rounded-N` | `radius` en points (ou `"full"`). Combinez avec `corner_style="continuous"` sur `Box` pour des coins de type squircle. |
| Remplissage et dégradés | `bg-COLOR`, `bg-linear-to-{t,tr,r,br,b,bl,l,tl}` + `from-*` / `via-*` / `to-*` | `fill` uni ou `LinearGradient` ; voir [Couleurs et dégradés](graphics.md#linear-gradients). |
| Bordures | `border` (1pt), `border-N`, `border-COLOR` | `border_width` en points et `border_color`. |
| Taille et espacement | `w-N`, `w-N%`, `w-full`, `h-N`, `h-N%`, `h-full`, `basis-N`, `p-N`, `gap-N` | `width`, `height`, `flex_basis`, `padding` et `gap`. |
| Typographie | `text-sm` (12pt), `text-base` (16pt), `text-lg` (20pt), `text-xl` (24pt), `title` (32pt), `text-COLOR` | `font_size` et `fill` du texte ; voir [Texte et polices](layout/text.md). |
| Retour à la ligne et débordement | `whitespace-*`, `wrap-*`, `overflow-*`, `overflow-x-*`, `overflow-y-*` | Règles de retour à la ligne du texte et de découpage lors du défilement. |

## Débordement et défilement

Définissez `overflow` (ou `overflow_x` et `overflow_y`) sur un `Box` pour découper les enfants et animer les décalages de défilement :

- `"auto"` : affiche une barre de défilement lorsque le contenu déborde
- `"scroll"` : affiche toujours une barre de défilement
- `"hidden"` : découpe le contenu et permet le défilement par code sans barre de défilement
- `"visible"` : autorise les enfants à dépasser de la boîte (les deux axes doivent être à `"visible"`)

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

Passez `to` pour les deux axes, `x` ou `y` pour un seul axe, ou `line` / `range` sur un bloc [Code](code.md) (numéros de ligne commençant à 1). Liez `scroll={offset}` sur plusieurs vues et animez `offset` avec `animate(...)` pour les faire défiler de manière synchronisée.

## Ancrages et requêtes de mise en page

Utilisez `Attach` pour maintenir une légende, un badge ou une étiquette ancré à un autre élément lorsqu’il se déplace, change de taille ou pivote :

```ebi-signature
Attach(
    target: Element,
    child: Element,
    at: List<Percent, 2> = [50%, 50%],
    origin: List<Percent, 2> = [50%, 50%],
    offset: List<Length, 2> = [0pt, 0pt]
): Element
```

`Attach(card, badge, at=[50%, 0%], origin=[50%, 100%], offset=[0pt, -6pt])` place le bas-centre de `badge` à 6 points au-dessus du haut-centre de `card` à partir de son cadre englobant aligné sur les axes après mise en page et rotation (hors enfants qui débordent) et monte les deux éléments. Laissez `child.position` à zéro et animez `offset` pour un mouvement relatif. Pour une démonstration en direct combinant `Attach` avec une caméra 2D panoramique, consultez [Scènes 2D et 3D](elements/scenes.md#2d-scenes-and-cameras).

Pour inspecter la géométrie statique initiale de mise en page avant le montage (hors pistes d’animation) :

| Fonction | Retourne |
| --- | --- |
| `element_bounds(item, within=group)` | Points `{min, max}` relatifs au centre du canevas. |
| `element_anchor(item, at=[50%, 50%], within=group)` | Point à un ancrage en pourcentage sur le cadre de `item`. |
| `local_to_world(item, point, within=group)` | Convertit des coordonnées locales de `item` (origine en haut à gauche sur `Box`) en coordonnées du canevas. |
| `world_to_local(item, point, within=group)` | Conversion inverse des coordonnées du canevas vers les coordonnées locales de `item`. |

Omettre `within` met en page `item` isolément.
