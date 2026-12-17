# Expressions de propriété

Utilisez le bouton de code à côté d’une propriété de l’inspecteur pour la piloter avec
[Ebi](syntax.md). L’expression reçoit la `value` normale ou animée par images clés
de la propriété et s’évalue au temps courant du clip ; l’expression finale produit
la nouvelle valeur.

```ebi
value + sin(t)
```

Pour bénéficier de la complétion par IA en ligne lors de l’édition d’expressions sur ordinateur, consultez l’[intégration GitHub Copilot](../editor/integrations/copilot.md).

## Écrire des expressions

Utilisez `return` lorsqu’un script comporte un branchement. Les parenthèses autour des conditions sont facultatives :

```ebi
if t < 1s {
    return value
} else if t < 2s {
    return value * 2
}
value * 3
```

Utilisez `condition ? yes : no` pour choisir une valeur ; seule la branche sélectionnée est exécutée :

```ebi
t < 1 ? 0 : 100
```

Les expressions de propriété prennent en charge les mathématiques, les listes, les fonctions typées, les variables locales et les [valeurs partagées](variables.md#sharing-values-between-clips). La construction de scènes, la planification d’animations, la lecture de ressources et les importations nécessitent une [scène Ebi](elements.md).

Par exemple, placez cette expression sur **Position**. Dans **Signals**, réglez **Gain** sur la distance souhaitée et choisissez une exportation numérique telle que `wave` pour **Level source**. Avec les valeurs par défaut locales, le clip se déplace de 25 pixels vers la droite. D’autres expressions et scènes peuvent utiliser `offset` comme source.

```ebi
sig level = reflect(0.25)
let gain = reflect(100)
export sig offset = level * gain
value + [offset, 0]
```

Pour partager une propriété numérique animée par images clés sans la modifier, mettez `export sig amount = value` sur la première ligne et `value` sur la dernière ligne.

## Valeurs des propriétés

* Les nombres exposent `value` et `x`.
* Les vecteurs 2D et 3D exposent `value` sous forme de liste numérique de taille fixe et fournissent
  `x`, `y` et (pour la 3D) `z`. Renvoyez une liste de la même taille.
* Les couleurs exposent un `Color` et les canaux `r`, `g`, `b` et `a` dans `0..1`. Renvoyez
  une couleur Ebi telle que `Rgb(r, g, b, alpha=0.5)` ou `Hsv(120deg, 0.8, 1)`.
* Les booléens et le texte renvoient `Bool` et `String`. Pour un choix discret, renvoyez
  sa clé d’option sous forme de chaîne de caractères.

Ajoutez directement un vecteur à une position animée :

```ebi
value + [0, sin(t * 4) * 20]
```

## Valeurs du projet et temps

* `t` est le temps d’expression du clip (`time` et `local_t` sont des alias). Ces
  valeurs ainsi que `duration` utilisent le type exact `Duration` d’Ebi, qui se convertit en
  secondes lorsqu’il est utilisé comme un `Number`.
* `fps` est la fréquence d’images effective utilisant le type exact `Rate` ; multiplier une
  durée par `fps` donne un nombre d’images.
* `canvas_width` et `canvas_height` donnent les dimensions du canevas du projet.
  `media_width` et `media_height` (alias `source_width` / `source_height`)
  donnent les dimensions de la source ou se replient sur celles du canevas.
* `seed` est un entier déterministe pour l’élément et le temps courants.

`frame_index(t, fps)` renvoie l’indice de l’image englobante.
`timecode(frame, fps, drop_frame=false)` formate un numéro d’image positif ou nul en timecode
SMPTE, et `timecode_parts` renvoie `{hours, minutes, seconds, frames}` :

```ebi
timecode(frame_index(t, fps), fps, drop_frame=true)
```

## Mathématiques et audio

`sin`, `cos` et `tan` acceptent des radians ou un angle tel que `45deg`.
`lerp(a, b, progress)` interpole des nombres ou des listes numériques de même taille. `trunc`
supprime la partie décimale d’un nombre.

`random()` renvoie un échantillon déterministe dans `[-1, 1)`. `shake()` produit
un bruit lisse au temps courant — passez une phase sans dimension pour contrôler sa vitesse
et des graines distinctes pour des axes indépendants :

```ebi
let phase = t * 8
value + [shake(phase, 0), shake(phase, 1)] * 12
```

`vol()` renvoie l’amplitude crête actuelle du mix audio complet dans `0..1`.
`vol([0, 2])` sélectionne les pistes audio en indexation à partir de zéro. `mouth()` et `mouth([0, 2])`
suivent les mêmes règles de sélection de pistes ; voir [Synchronisation labiale](lip-sync.md).

## Erreurs

Lorsqu’une expression est vide, désactivée, échoue ou renvoie le mauvais type,
Shrimply revient à la valeur normale ou animée par images clés de la propriété.
