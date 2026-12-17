# Formes et icônes

## Tracés vectoriels

Utilisez `Path` pour dessiner des polylignes, des arcs de cercle et des formes vectorielles fermées. Chaque segment commence là où le précédent s’est terminé : `{to = [x, y]}` trace une ligne droite et `{center = [cx, cy], sweep = angle}` balaye un arc autour de `center` (les angles positifs tournent dans le sens horaire ; `360deg` trace un cercle complet).

```ebi-demo-open
mut head = 0.25

Path(start=[-110pt, -24pt], segments=[
    {to=[-58pt, -24pt]},
    {center=[-58pt, 0pt], sweep=90deg},
    {to=[-34pt, 32pt]},
], width=6pt, cap="round", fill=Color("blue2"))

Path(position=[18pt, 0pt], start=[26pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, fill=Color("purple3"))

Path(position=[102pt, 0pt], start=[28pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, width=5pt, cap="round", progress=head, span=0.35, fill=Color("orange3"))

animate(head, to=1, duration=1.8s, ease="linear")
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
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Catalogue | `variant` |
| --- | --- | --- |
| `"adw"` (par défaut) | Adwaita et GNOME Icon Development Kit | `"symbolic"` (suffixe `-symbolic` facultatif sur `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (par défaut), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (par défaut), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Définissez une dimension (`width` ou `height`) pour redimensionner proportionnellement, ou les deux pour centrer l’icône dans cette boîte tout en conservant son rapport d’aspect. Vous pouvez également appeler `Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
