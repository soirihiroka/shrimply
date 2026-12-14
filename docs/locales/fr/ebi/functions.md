# Fonctions

Donnez à une fonction des paramètres typés et un type de retour, puis appelez-la par son nom ou
avec la [syntaxe par balises XML](syntax.md#xml-tag-syntax).

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

Les fonctions génériques prennent en charge les paramètres de type par défaut (`<T = Data>`) et
les contraintes (`<T: Numeric>`). Passez les arguments de type dans l’ordre de déclaration
ou nommez-les, comme dans `choose<Right = String>(...)`. Les arguments positionnels
précèdent les arguments nommés. Un argument de type omis peut toujours être inféré ou utiliser
sa valeur par défaut déclarée. Les alias de types génériques acceptent également les arguments nommés.

## Fonctions pures et capacités

Les fonctions sont pures par défaut : elles peuvent lire leurs arguments, des valeurs
`let` externes immuables et des fonctions auxiliaires pures, et elles peuvent modifier des variables locales temporaires.
Lire ou écrire un état externe, recevoir des signaux dynamiques ou effectuer des lectures externes
nécessite des capacités explicites dans la déclaration :

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` autorise les paramètres mutables et les écritures observables.
- `sig` autorise les paramètres de signaux dynamiques et les retours de signaux.
- `ref` autorise la lecture d’un état externe mutable ou de signal, ou de ressources externes.

Les capacités font partie du type d’une fonction (comme `fn (value: Number): Number`
ou `fn<ref> (): Number`), et l’appelant doit autoriser chaque capacité requise par
les fonctions qu’il appelle. Le booléen `assert(condition, message=...)` et les requêtes de données
en lecture seule sont purs.

## Paramètres et retours de signaux

Un paramètre ordinaire échantillonne la valeur courante au moment de l’appel. Marquez un paramètre
et un type de retour avec `sig` (et attribuez la capacité `<sig>` à la fonction) pour
garder les valeurs dynamiques :

```ebi
fn<sig> twice(sig value: Number): sig Number {
    return value * 2
}

mut count = 1
sig doubled = twice(count)
let saved = doubled
count = 2
assert(doubled == 4)
assert(saved == 2)
```

Un paramètre `sig` accepte également les constantes. Écrivez `: sig List<Number>` pour retourner
une liste dynamique.

## Fonctions anonymes

Les fonctions anonymes utilisent la même syntaxe typée de paramètres et de retour, et capturent
les liaisons lexicales :

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## Application partielle

Fournissez un ou plusieurs arguments nommés à une fonction à clause unique tout en laissant au
moins un argument obligatoire libre pour créer une nouvelle fonction correspondant aux paramètres
restants. Ebi vérifie immédiatement le type des arguments liés. Une fois tous les arguments obligatoires
fournis, Ebi appelle la fonction et remplit tout paramètre optionnel omis
avec sa valeur par défaut.

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

Les arguments liés ordinaires sont échantillonnés lors de la création de la fonction partielle,
tandis que les paramètres `sig` liés restent dynamiques. Les fonctions partielles peuvent être passées en
arguments, retournées, stockées dans des enregistrements ou des listes, ou transmises à des
[fonctions GPU](#gpu-functions).

## Clauses de fonction gardées

Une fonction peut déclarer plusieurs clauses disjointes sélectionnées par des littéraux de chaîne ou
des raffinements numériques :

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int` est un raffinement entier de `Number`. Les comparaisons nécessitent des unités correspondantes
(telles que `Duration <= 1s`). Les domaines des clauses doivent être prouvablement disjoints : des clauses qui se chevauchent
provoquent une erreur de compilation plutôt que d’être résolues selon l’ordre du code source.

## Documentation des fonctions

Placez des lignes de commentaires `#` ou `##` consécutives directement au-dessus d’une déclaration de fonction
pour la documenter. Le serveur de langage affiche le résumé Markdown au survol,
lors de la complétion et dans l’aide à la signature. Utilisez `@param` pour les paramètres, `@returns` pour le
résultat et `@example` pour les exemples :

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

Écrivez des commentaires de documentation distincts au-dessus des clauses surchargées pour décrire chaque clause.

## Fonctions GPU

Une fonction Ebi qui prend `ctx: ShaderContext` et retourne un `Color` peut s’exécuter
sur le GPU par texel via `ShaderTexture` ou `Material.shader`. Utilisez
l’[application partielle](#partial-application) pour lier par nom des variables uniformes et des paramètres
`sig` dynamiques :

```ebi-demo-open
fn<sig> rings(ctx: ShaderContext, sig phase: Number, shadow: Color, tint: Color): Color {
    let x = ctx.aspect * (2 * ctx.u - 1) - 0.26 * cos(phase)
    let y = 2 * ctx.v - 1 - 0.26 * sin(phase)
    let distance = hypot(x, y)
    let wave = 0.5 + 0.5 * cos(20 * distance - 3 * phase)
    let glow = wave * wave / (1 + 1.15 * distance * distance)
    return Rgb(
        lerp(shadow.to_rgb().red, tint.to_rgb().red, glow),
        lerp(shadow.to_rgb().green, tint.to_rgb().green, glow),
        lerp(shadow.to_rgb().blue, tint.to_rgb().blue, glow),
    )
}

fn<sig> plasma(ctx: ShaderContext, sig phase: Number): Color {
    let x = ctx.aspect * (2 * ctx.u - 1)
    let y = 2 * ctx.v - 1
    let flow_x = x + 0.38 * sin(2 * y + 0.95 * cos(3 * x + phase))
    let flow_y = y + 0.33 * cos(2.4 * x - 0.95 * sin(3 * y - phase))
    let current = sin(3.8 * flow_x + 2.6 * flow_y + 1.4 * sin(2.7 * flow_y - phase))
    let shear = cos(1.7 * flow_x - 4.6 * flow_y + 1.2 * sin(2.1 * flow_x + phase))
    let seam = sin(4.5 * flow_y + 2.4 * flow_x + 1.6 * current)
    let glow = 0.5 + 0.24 * current + 0.18 * shear + 0.08 * seam
    let rim = 1 - abs(seam)
    let hue = TAU * (0.56 + 0.89 * glow - 0.21 * shear)
    let highlight = glow * glow * (0.6 * glow + 0.18 * rim * rim)
    let chroma = 0.5 * glow * (1 - highlight)
    return Rgb(
        highlight + chroma * (1 + cos(hue)),
        highlight + chroma * (1 + cos(hue - TAU / 3)),
        highlight + chroma * (1 + cos(hue + TAU / 3)),
    )
}

mut progress = 0
sig phase = TAU * progress
let ripple_shader = rings(phase = phase, shadow = Color("dark4"), tint = Color("blue1"))
let plasma_shader = plasma(phase = phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = plasma_shader)}/>
    </Box>
</Box>
animate(progress, to = 1, duration = 6s, ease = "linear")
```

### `ShaderContext` et sous-ensemble pris en charge

- `ctx.u`, `ctx.v` et `ctx.uv` fournissent les coordonnées normalisées depuis le coin supérieur gauche.
- `ctx.resolution` donne la taille de la texture en pixels, `ctx.aspect` est la largeur
  divisée par la hauteur, et `ctx.dpi` donne le DPI de la fenêtre d’affichage.
- Les arguments liés restent vérifiés par le système de types ; les paramètres `sig` liés sont échantillonnés à chaque
  image et mettent automatiquement à jour la texture GPU.
- Omettez `size` sur `ShaderTexture` pour correspondre aux dimensions en pixels de l’image `Image`,
  ou passez `size` pour obtenir une [Texture](types/textures.md) à résolution fixe.
- Types d’entrée liés pris en charge : `Number` sans unité, `Bool`, `Color` et
  listes numériques de taille fixe.
- Constructions de corps prises en charge : arithmétique, comparaisons, `let`, `if`, `return`,
  indexation constante de liste, `Rgb`, littéral `Color`, lectures de canaux RGB, fonctions mathématiques prises en charge
  et appels directs à des fonctions auxiliaires pures. L’évaluation GPU utilise des flottants 32 bits ;
  retournez des canaux de couleur finis et normalisés.

### Mathématiques sur CPU et GPU

Le code Ebi ordinaire ainsi que les shaders de texture, de matériau, de sommet et de fragment partagent
des opérations scalaires et vectorielles. Les opérations scalaires incluent `fract`, `lerp`,
`smoothstep`, `clamp` et la trigonométrie. Les opérations vectorielles incluent `dot`,
`norm`, `normalize` et `cross`. Utilisez des listes de longueur fixe de deux à quatre
nombres pour les vecteurs de shader et de trois nombres pour `cross`. La normalisation d’un vecteur nul
retourne zéro.

Les deux fonctions de bruit de gradient prennent une `List<Number, 2>` à deux éléments et retournent
`[value, dx, dy]`, où `dx` et `dy` sont les dérivées partielles analytiques
par rapport aux coordonnées d’entrée. Utilisez-les dans du code Ebi ordinaire ainsi que dans les shaders
de sommet et de fragment de maillage.

| Fonction | Grille et interpolation |
| --- | --- |
| `perlin_noise([x, y])` | Bruit de Perlin amélioré avec interpolation quintique sur une grille carrée. |
| `simplex_noise([x, y])` | Bruit de gradient simplex avec atténuation radiale sur une grille triangulaire. |

### Exporter en WGSL

`shader_wgsl(shader = ripple_shader)` retourne le code source de calcul WGSL généré
sans exécuter de passe GPU. Un hôte WebGPU lie une texture de stockage RGBA8 au
groupe 0, liaison 0, et distribue le calcul en groupes de travail de 8×8. La liaison 1 est un tampon en lecture seule
de flottants 32 bits compactés commençant par le DPI, suivi des arguments liés aux
décalages nommés dans le source généré (`Bool` utilise 0/1 ; `Color` utilise
des canaux sRGBA directs).
