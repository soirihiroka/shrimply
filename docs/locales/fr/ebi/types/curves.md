# Courbes

```ebi-demo-open
let route = Curve(keys=[
    Keyframe(time=0s, value=-138pt, interpolation="linear"),
    Keyframe(time=1s, value=0pt),
    Keyframe(time=2s, value=138pt),
    Keyframe(time=3s, value=-138pt)
])
mut position_x = -138pt
let track = <Box w-300 h-4 rounded-full bg-dark3 x_align={Align.Center} y_align={Align.Center}/>
let marker = <Box w-34 h-34 rounded-full fill="green3" position={[position_x,0pt]} x_align={Align.Center} y_align={Align.Center}/>
track
marker
animate(position_x, curve=route)
```

Changez l’interpolation de la première clé en `"hold"`. Le point reste à sa première position jusqu’à la clé suivante. `"linear"` se déplace à vitesse constante, tandis que `"bezier"` effectue un lissage entre les clés.

## Valeurs à images clés

Une `Curve<T>` associe le temps à un scalaire numérique ou à une `List` numérique de taille fixe.

```ebi-signature
curve.sample(time: Duration): T
curve.at(progress: Number): T
curve.duration(): Duration
```

`sample` utilise un horodatage exact ; `at` utilise une progression normalisée
entre 0 et 1. Les valeurs en dehors de l’intervalle des clés conservent
l’extrémité la plus proche. Les temps négatifs échouent.

`animate` prend soit `to=` avec une durée, soit `curve=`. Avec une courbe, la
durée correspond par défaut à son dernier horodatage ; une durée explicite la
réajuste dans le temps. `ease` ne peut pas être combiné avec `curve`.

## Arguments d’image clé

`Keyframe(time: Duration, value: T, ...)` renvoie un enregistrement utilisé dans
`Curve(keys=[...])`. Toutes les clés doivent avoir des unités et des longueurs
de `List` identiques.

| Argument | Type / valeur par défaut | Signification |
| --- | --- | --- |
| `time` | `Duration` ; obligatoire | Horodatage ; la première clé vaut zéro, les temps suivants sont strictement croissants. |
| `value` | Scalaire numérique ou `List` numérique de taille fixe ; obligatoire | Valeur à cette clé. |
| `interpolation` | `"bezier"` (par défaut), `"linear"`, `"hold"` | Façon dont cette clé se connecte à la suivante. |
| `tangents` | `"auto_clamped"` (par défaut), `"auto"`, `"manual"` | Poignées automatiques avec ou sans limitation de dépassement, ou poignées manuelles. |
| `handle_in` / `handle_out` | `{time: Duration, value: T}` optionnel | Décalages par rapport à cette clé ; le temps entrant est négatif ou nul, le temps sortant est positif ou nul. |

Reflétez la `List` de clés pour l’éditer dans Shrimply. Les courbes autorisent
de 2 à 4 096 clés, jusqu’à 256 canaux et 65 536 composantes clé/canal ; une durée
finie est d’au plus deux heures. Les poignées doivent rester ordonnées dans
chaque segment.

## Trajectoires géométriques

`Curve(points=[[0,0], [10,20], [30,20]])` définit une trajectoire sans horloge.
`at(progress)` échantillonne la distance le long de celle-ci ; `direction(progress)`
renvoie sa tangente. Animez une valeur de progression scalaire pour contrôler la
vitesse de déplacement. Les fonctions temporisées `sample`, `duration` et
`animate(curve=...)` nécessitent des images clés.

Passez une trajectoire 2D comme cible de `move_to`. Ses premier et dernier
points définissent les positions de départ et d’arrivée de l’élément. Utilisez
deux coordonnées en `pt` ou deux pourcentages à chaque point, avec les mêmes
unités tout du long.

```ebi
let arc = Curve(points=[[-120pt, 80pt], [0pt, -75pt], [120pt, 80pt]])
marker.move_to(arc, duration=800ms)
```

Les trajectoires géométriques utilisent par défaut une temporisation linéaire et
acceptent `ease=`. Les trajectoires à images clés utilisent leurs horodatages et
leurs poignées de lissage. Définissez `duration=` pour les réajuster dans le temps.
