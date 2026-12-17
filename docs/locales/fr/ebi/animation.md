# Animation

Ebi dispose les animations dans le temps comme une [Box](layout.md) dispose les éléments dans l’espace. Un élément `Animation` planifie ses enfants. Ses attributs `gap`, `padding` et `margin` prennent des durées telles que `250ms`, tandis que les formes continuent d’utiliser des points ou des pourcentages pour leurs positions.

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


## Flux et espacement

| Contrôle | Effet sur la chronologie |
| --- | --- |
| `flow="parallel"` | Les enfants s’exécutent ensemble par défaut. Chacun a sa propre durée. Un groupe dimensionné automatiquement prend la durée la plus longue parmi ses enfants dans le flux, plus son propre padding. |
| `flow="sequence"` | Les enfants s’exécutent dans l’ordre. Les instructions d’animation de premier niveau s’exécutent également dans l’ordre. |
| `gap` | Insère un délai entre des enfants adjacents dans une séquence. |
| `stagger={150ms}` | En flux parallèle, ajoute 150ms au délai de départ de chaque enfant successif. Les enfants absolus conservent leur propre minutage et ne comptent pas dans le délai. |
| `padding`, `padding_start`, `padding_end` | Réservent du temps au début et à la fin d’un groupe. `padding` définit les deux côtés, et les attributs spécifiques à chaque côté peuvent le surcharger. |
| `margin`, `margin_start`, `margin_end` | Réservent du temps autour d’un enfant dans le flux de son parent. `margin` définit les deux côtés. |
| `wait(500ms)` | Ajoute une pause explicite en tant qu’enfant ou instruction de premier niveau. |
| `wait_until("reveal", at=2s)` | Maintient la scène courante jusqu’à deux secondes depuis le début de la source Ebi. |


### Synchroniser avec la narration

Utilisez `wait_until` directement dans le script d’entrée, une seule fois par nom littéral unique. Un repère doit arriver au moment ou après la fin de l’animation précédente. L’action suivante démarre au repère, de sorte que modifier une pause antérieure laisse les repères ultérieurs aux instants prévus.

```ebi-scene
scenes/cues.ebi
```

Dans Shrimply, faites glisser un nom le long du bas du clip Ebi pour modifier son instant pour ce clip. Le marqueur s’aimante sur une image du projet et reste dans les pauses disponibles. Relâchez pour enregistrer une modification, ou annulez pour rétablir l’ancien instant. Les poignées de rognage du clip ont la priorité sur les bords. Les étiquettes apparaissent lors du passage d’origine au niveau supérieur. Vous pouvez aussi modifier l’instant dans l’inspecteur, y compris lorsque les étiquettes sont trop rapprochées pour s’afficher. La CLI accepte une surcharge de durée telle que `--set cue.reveal='"3/2s"'`.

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
| `transform_to(to)` | Métamorphose une forme en une forme cible tout en conservant l’identité du récepteur. |
| `transform_from_copy(from)` | Anime le récepteur à partir d’une copie de la source, en laissant la source en place. |
| `fill_to(color)` | Modifie le remplissage. |
| `fade_in()`, `fade_out()` | Anime l’opacité. |
| `create()`, `uncreate()` | Dessine ou efface un contour vectoriel. |
| `write()`, `unwrite()` | Trace et remplit ou efface un contour. |
| `grow_from_center()`, `shrink_to_center()` | Met à l’échelle un élément de taille fixe, centré et sans rotation. |
| `expand_x(origin=50%)`, `stretch_x_to(number, origin=50%)` | Révèle ou met à l’échelle horizontalement à partir d’une origine. |
| `ripple(origin=[0.5, 0.5], tint=..., grain=1)` | Joue une onde de pression transitoire sur une `Box` (`[0, 0]` en haut à gauche jusqu’à `[1, 1]` en bas à droite ; durée par défaut `825ms`). |

Utilisez `animate(input, to=value, duration=1s)` pour modifier une [variable mutable](variables.md). Passez `curve=` pour animer à travers des [images clés](types/curves.md).

### Balises XML d’animation

Chaque méthode d’animation d’élément dispose aussi d’une balise équivalente avec majuscule initiale (telle que `<MoveTo>`, `<Shift>`, `<RotateTo>`, `<ScaleTo>`, `<FadeIn>`, `<FadeOut>`, `<FillTo>`, `<Create>`, `<Write>`, `<TransformTo>` et `<Ripple>`) qui hérite de `target={element}` depuis un groupe `<Animation target={...}>` englobant (comme dans l’exemple `duration="match_parent"` ci-dessus).

### Transformer des formes

```ebi-scene
scenes/transform.ebi
```


Passez des listes de même taille pour transformer plusieurs formes ensemble. L’appariement suit l’ordre des listes. Avec `match_shapes=true`, les géométries locales identiques sont appariées en premier, en ignorant position, rotation, échelle et couleur. Les formes restantes sont appariées dans l’ordre.

Utilisez des éléments `Path` statiques ou des éléments `Box` vides avec des longueurs fixes et des remplissages unis. Appariez les contours ouverts entre eux, les contours fermés entre eux et les formes remplies entre elles. Utilisez les mêmes coordonnées parentes, alignement, style de contour, bordure, effets, étirement et révélation pour chaque paire. Pour un tracé centré, définissez les deux alignements de la Box sur `Align.Center`. Laissez le remplissage interne, le découpage et les matériaux sur une Box conteneur. La transformation pilote ensemble la forme, la position, la rotation, l’échelle, le remplissage et l’opacité.

## Vérifications visuelles

Utilisez `assert(inside_canvas(card), at=1s)` pour détecter un élément hors écran. Les autres relations incluent `above`, `below`, `left_of`, `right_of`, `contains`, `overlaps`, `disjoint` et `touches`. Par exemple, `always(one.above(two))` vérifie l’ensemble de l’animation.
