# Animation

Ebi dispose les animations dans le temps comme une [Box](elements/box.md) dispose les éléments dans l’espace. Un élément `Animation` planifie ses enfants. Ses attributs `gap`, `padding` et `margin` prennent des durées telles que `250ms`, tandis que les formes continuent d’utiliser des points ou des pourcentages pour leurs positions.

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

Les carrés bleu et violet ont des actions de déplacement et de rotation distinctes. Le carré bleu oscille de haut en bas et tourne en même temps. Le carré violet monte, fait une pause correspondant à la durée de `gap` plus la marge initiale de la rotation, tourne sur place, puis redescend. Le carré orange démarre à `750ms`, et le carré vert exécute quatre cycles courts. Essayez de changer `gap` du carré violet à `0ms` ou `offset` du carré orange à `1s`.

## Flux et espacement

| Contrôle | Effet sur la chronologie |
| --- | --- |
| `flow="parallel"` | Les enfants s’exécutent ensemble par défaut. Chacun a sa propre durée. Un groupe dimensionné automatiquement prend la durée la plus longue parmi ses enfants dans le flux, plus son propre padding. |
| `flow="sequence"` | Les enfants s’exécutent dans l’ordre. Les instructions d’animation de premier niveau s’exécutent également dans l’ordre. |
| `gap` | Insère un délai entre des enfants adjacents dans une séquence. |
| `padding`, `padding_start`, `padding_end` | Réservent du temps au début et à la fin d’un groupe. `padding` définit les deux côtés, et les attributs spécifiques à chaque côté peuvent le surcharger. |
| `margin`, `margin_start`, `margin_end` | Réservent du temps autour d’un enfant dans le flux de son parent. `margin` définit les deux côtés. |
| `wait(500ms)` | Ajoute une pause explicite en tant qu’enfant ou instruction de premier niveau. |

Imbriquez les deux flux pour construire des séquences indépendantes à l’intérieur d’un même groupe parallèle. Dans la démo, les mouvements vers le haut et vers le bas du carré bleu forment une séquence tandis que sa rotation s’exécute en parallèle.

## Aligner les actions dans une durée fixe

Définissez l’attribut `duration` d’un groupe pour lui attribuer une fenêtre temporelle. Utilisez `justify` pour répartir le temps disponible restant dans cette fenêtre, après le padding, les écarts et les marges. Chaque carré ci-dessous effectue la même montée et le même retour dans une fenêtre de trois secondes.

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

- `start`, `center` et `end` placent la séquence en bloc. En flux parallèle, `center` et `end` alignent chaque enfant individuellement par rapport à la fenêtre.
- `between` place tout le temps disponible entre les déplacements, de sorte que ce carré reste le plus longtemps en haut.
- `around` attribue aux bords extérieurs la moitié du temps disponible accordé à l’espace entre les déplacements. `evenly` attribue la même part à chaque espace.

## Dimensionner, décaler et tronquer un groupe

| Contrôle | Effet sur la chronologie |
| --- | --- |
| `duration="auto"` | Valeur par défaut. Mesure les enfants du groupe situés dans le flux. |
| `duration="match_parent"` | Utilise la durée de contenu du parent contraint après déduction du padding et des marges de l’enfant. Attribuez au parent une durée fixe ou une durée résolue depuis son propre parent. |
| `offset` | Décale un enfant plus tôt ou plus tard par rapport à son début planifié. Un enfant relatif conserve son emplacement d’origine dans la séquence. |
| `position_mode="absolute"` | Place un enfant à partir du début du contenu du parent, augmenté de son décalage et de sa marge initiale. Il n’occupe aucun temps dans le flux du parent. |
| `overflow="hidden"` | Valeur par défaut. Tronque les actions des enfants à la fenêtre du groupe. Un mouvement tronqué conserve la valeur atteinte à la limite. |
| `overflow="visible"` | Permet aux enfants de continuer à s’exécuter au-delà de la fenêtre du groupe, dans la limite de toute contrainte temporelle englobante. |

Le carré bleu utilise toute la fenêtre avec padding pour monter et descendre. La montée du carré violet commence `250ms` plus tôt dans sa séquence, et son retour conserve son début d’origine. Le carré orange se fige à mi-descente lorsque son groupe se termine. Le carré vert achève le même déplacement car son groupe autorise le débordement.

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

## Réutiliser et répéter un plan

Affectez une `Animation` à une variable ou renvoyez-la depuis une fonction, puis placez-la là où vous souhaitez qu’elle soit jouée. La fonction `bob` de la démo renvoie une séquence. `bob(green, 350ms).repeat(4)` la joue quatre fois aux côtés des autres objets. Utilisez `.repeat(forever)` pour un cycle positif et fini qui continue de s’exécuter. Une fenêtre englobante fixe peut tronquer une boucle infinie. Utilisez `wait(forever)` pour maintenir indéfiniment l’image actuelle.

## Méthodes d’animation

Appelez ces méthodes sur un élément ou une liste d’éléments. Une action affiche sa cible lorsqu’elle démarre. Affichez un élément visuel plus tôt en plaçant son nom ou son XML directement dans le script ou en tant qu’enfant d’une `Animation`. Définissez `duration` et `ease` selon vos besoins. La durée par défaut est `300ms`. Le mouvement utilise `"spring"` par défaut, tandis que le fondu, le remplissage et l’apparition utilisent `"smootherstep"` par défaut.

| Méthode | Effet |
| --- | --- |
| `move_to([x, y])`, `shift([dx, dy])` | Définit une position ou ajoute un décalage. Utilisez des longueurs ou des pourcentages. |
| `rotate_to(angle)`, `scale_to(number)` | Effectue une rotation ou une mise à l’échelle. Une `Box` tourne autour du centre de son rectangle de mise en page résolu. |
| `fill_to(color)` | Modifie le remplissage. |
| `fade_in()`, `fade_out()` | Anime l’opacité. |
| `create()`, `uncreate()` | Dessine ou efface un contour vectoriel. |
| `write()`, `unwrite()` | Trace et remplit ou efface un contour. |
| `grow_from_center()`, `shrink_to_center()` | Met à l’échelle un élément de taille fixe, centré et sans rotation. |
| `expand_x(origin=50%)`, `stretch_x_to(number, origin=50%)` | Révèle ou met à l’échelle horizontalement à partir d’une origine. |
| `ripple()` | Joue une [ondulation d’appui](elements/box.md#ripple-effects) sur une Box. La durée par défaut est `825ms`. |

Utilisez `animate(input, to=value, duration=1s)` pour modifier une [variable mutable](variables.md). Passez `curve=` pour animer à travers des [images clés](types/curves.md).

## Vérifications visuelles

Utilisez `assert(inside_canvas(card), at=1s)` pour détecter un élément hors écran. Les autres relations incluent `above`, `below`, `left_of`, `right_of`, `contains`, `overlaps`, `disjoint` et `touches`. Par exemple, `always(one.above(two))` vérifie l’ensemble de l’animation.
