# Formes et icônes

Utilisez `Path` pour tracer des lignes, des arcs, des cercles et des formes fermées. Chaque segment commence à l’extrémité du précédent. Une ligne désigne son point d’arrivée avec `to`. Un arc désigne son `center` et son `sweep`. La distance entre le point courant et le centre définit le rayon. Les angles positifs balaient dans le sens horaire, les angles négatifs dans le sens antihoraire, et 360 degrés forment un cercle complet.

```ebi-demo-open
Path(start = [-52pt, -24pt], segments = [
    {to = [0pt, -24pt]},
    {center = [0pt, 0pt], sweep = 90deg},
    {to = [24pt, 32pt]},
], width = 6pt, cap = "round", fill = Color("blue2"))

Path(position = [95pt, 0pt], start = [24pt, 0pt],
    segments = [{center = [0pt, 0pt], sweep = 360deg}],
    closed = true, fill = Color("purple3"))
```

Un tracé ouvert utilise un contour de 1pt par défaut. Définissez `width` pour le modifier. Un tracé fermé relie ses premier et dernier points et remplit la zone délimitée, sauf si vous définissez une largeur de contour. `cap` accepte `"butt"` (par défaut), `"round"` ou `"square"`. `join` accepte `"round"` (par défaut), `"bevel"` ou `"miter"`.

Utilisez les [couleurs et dégradés](../types/colors.md) pour le remplissage et les [méthodes d’animation](../animation.md#animation-methods) pour déplacer ou révéler les tracés. Utilisez `Box` pour les éléments rectangulaires qui nécessitent également une mise en page ou des coins arrondis.

## Icônes

Utilisez `Icon` pour dessiner à partir d’un jeu d’icônes intégré. Utilisez `fill` ou les utilitaires de dégradé pour colorer le tracé, y compris ses contours. Les icônes sont des tracés vectoriels qui s’adaptent à l’échelle de la scène.

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Graphismes | `variant` |
| --- | --- | --- |
| `adw` (par défaut) | Adwaita et le GNOME Icon Development Kit | `symbolic` |
| `fluent` | Microsoft Fluent UI System Icons | `regular` (par défaut), `filled`, `light` |
| `material` | Google Material Symbols | `outlined` (par défaut), `rounded`, `sharp`, `outlined-filled`, `rounded-filled`, `sharp-filled` |

Les noms Adwaita acceptent le suffixe facultatif `-symbolic`. Fluent et Material utilisent des noms tels que `mail`, `arrow_left` et `calendar_month`. La disponibilité varie selon l’icône et la variante. L’API prend en charge les illustrations basées sur des tracés et signale une erreur pour les icônes nécessitant des images intégrées ou des effets SVG.

Par défaut, une icône utilise sa taille source. Définissez `width` ou `height` pour la dimensionner proportionnellement. Si les deux sont définis, l’illustration est centrée dans le cadre tout en conservant ses proportions. Les icônes acceptent les propriétés habituelles de mise en page et d’animation des éléments, notamment l’opacité, la rotation et l’échelle. Vous pouvez également appeler `Icon("search", set = "material", width = 24pt, fill = Color("blue2"))`.
