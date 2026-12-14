# Types de données

Les types intégrés incluent `Number`, `Bool`, `String`, `Color`, les unités numériques, `Fraction`, `Element`, `Font`, `Random`, `Option<T>`, `List<T, N>`, `Array<T>`, `Dict`, `Data`, `DataFrame`, `Curve`, `Texture`, les enregistrements, les énumérations et les unions littérales.

API détaillées pour les types composés et spécialisés :

- [Collections](types/collections.md) — `List<T, N>`, découpage (slicing), `Array<T>`, `Dict`, `Counter`, `ChainMap` et `OrderedDict`
- [DataFrames et SQL](types/dataframes-and-sql.md) — `DataFrame`, `Series` et requêtes SQL typées `query<T>`
- [Couleurs](types/colors.md) — espaces colorimétriques, mélange, ajustements perceptuels et conversions
- [Courbes](types/curves.md) — courbes à images clés et tracés géométriques
- [Textures](types/textures.md) — création de `Texture`, filtres, masques et composition

## Nombres, unités et arithmétique exacte

- **Arithmétique exacte :** les nombres et le temps utilisent une arithmétique rationnelle vérifiée afin que les montages n’accumulent jamais de dérive en virgule flottante. `Fraction(num, den)` expose `.numerator` et `.denominator`.
- **Durées :** `0.5s`, `250ms`, `7m`, `4m1s`, `1s250ms` (unités composées par ordre décroissant `m`, `s`, `ms`).
- **Mise en page et angles :** `pt`, `px` (`96px == 72pt`), `%`, `deg`. Les unités incompatibles provoquent une erreur explicite.
- **Vecteurs et matrices :** les `List` numériques prennent en charge l’arithmétique élément par élément, `dot`, `norm`, `cross` et `concat(a, b)`. Les listes imbriquées en ordre ligne par ligne (`List<List<Number, 3>, 2>`) prennent en charge la multiplication matricielle `*`, `transpose` et `inverse` (jusqu’à 64×64).

### Transtypages scalaires et conversions

Les appels de fonction tentent d’abord une correspondance exacte de type, puis autorisent un transtypage scalaire pris en charge par argument (par exemple, passer `"1.5"` à un paramètre `Number`). Une chaîne invalide échoue avec une erreur de conversion.

- Une `Duration` est convertie en secondes exactes lorsqu’elle est passée à un paramètre `Number`, renvoyée par une expression `Number`, ou combinée dans des opérations arithmétiques ou des comparaisons telles que `2 + 500ms` ou `500ms < 1`. Mettre une durée à l’échelle par un nombre renvoie une `Duration` ; diviser deux durées renvoie un rapport sans unité.
- Un `Number` passé à un paramètre `Duration` est interprété comme des secondes (`wait(0.5)` attend `500ms`).
- Passer un `Number` ou une `Duration` à un paramètre `String` le formate comme `str(value)` (le formatage par défaut des durées utilise les secondes et les millisecondes, par exemple `"1s500ms"`, ou des fractions exactes comme `"1/3s"`). Lorsque deux clauses nécessitent le même nombre de transtypages, Ebi privilégie celle comportant le moins de conversions en chaîne.

Constructeurs et analyseurs explicites :

- `float(value)` — analyse les chaînes décimales ou de durée et convertit les durées en secondes.
- `int(value)` — analyse les chaînes d’entiers ou de durée, tronque les nombres vers zéro et convertit les booléens en `0` ou `1`.
- `bool(value)` — convertit les nombres nuls/non nuls et les chaînes `"false"`/`"true"`.
- `Duration(value)` — convertit des secondes ou analyse des chaînes avec unités telles que `"1s500ms"`.
- `try_int`, `try_float`, `try_bool`, `try_duration` — renvoient `Option<T>` lorsque l’analyse peut échouer.
- `str(value, format=...)` — formate n’importe quelle valeur sous forme de texte.

## Chaînes de caractères et formatage

Les chaînes ordinaires interpolent les expressions et les spécifications de format de style Python sans préfixe `f`. Les chaînes brutes `r"..."` conservent les accolades littéralement tout en préservant les séquences d’échappement standard (`\n`, `\"`). Les accolades doublées écrivent des accolades littérales. Les guillemets triples (`"""..."""` / `'''...'''`) préservent le texte sur plusieurs lignes.

```ebi-demo
let num = 42
let binary = "bits={num:08b}"
let fraction = "share={0.125:.1%}"
let literal = r"{this is literal text}"
mut count = 1
sig caption = "count={count}"
count = 2
{binary=binary, fraction=fraction, literal=literal, caption=caption}
```

`str(value, format="08b")` utilise le même formateur (`b`, `o`, `x`, `X`, `d`, `c`, `f`, `F`, `e`, `E`, `g`, `G`, `%`, `conversion="s"|"r"|"a"`, alignement, remplissage, signe et précision ; la locale `n` est rejetée).

Les méthodes de chaîne opèrent sur des valeurs scalaires Unicode : `len()` (ou `len(text)`), `trim()`, `split(separator)` (séparateur non vide, préserve les morceaux vides), `replace(from, to)`, et `pad_start` / `pad_end` / `pad_center(width, fill?)` (remplissage d’un seul caractère, espace par défaut).

## Enregistrements, énumérations, options et unions

Les types d’enregistrement sont structurels et se composent avec `&` et `-` :

```ebi
type RunInfo = { run: String, n: Number }
type Measurements = { x: Number, y: Number }
type Sample = RunInfo & Measurements
type Coordinates = Sample - RunInfo
```

- Les **énumérations** prennent en charge les données associées et le [`match`](syntax.md#match-statements) exhaustif.
- **`Option<T>`** représente une valeur optionnelle (`Some` / `None`). Utilisez `option.unwrap(default)` pour extraire une valeur ou revenir à une valeur par défaut.
- Les **unions de littéraux de chaîne** définissent des ensembles fermés de choix et peuvent être nommées avec `type` :

```ebi-demo
type Variant = "before" | "after"
fn select_variant(variant: Variant): Variant { return variant }
select_variant("before")
```

La bibliothèque standard fournit `Easing` et `EditAnimation`, et vous pouvez définir des alias plus restreints tels que `type AnimationType = "type" | "morph"`.

## Valeurs aléatoires

`Random(seed=42)` crée une source aléatoire déterministe (la graine vaut `0` par défaut). Les graines et les indices d’échantillon sont des entiers 64 bits positifs ou nuls. Chaque méthode prend un indice d’échantillon explicite, de sorte que l’échantillonnage dans n’importe quel ordre donne des résultats identiques :

```ebi-demo
let rng = Random(seed = 42)
let x = rng.number(0, min = -40%, max = 40%)
let count = rng.integer(1, min = 1, max = 5)
let visible = rng.chance(2, probability = 0.75)
let direction = rng.choose(3, [-1, 1])
{x=x, count=count, visible=visible, direction=direction}
```

`number` et `integer` incluent `min` et excluent `max`. Sans bornes, `number` échantillonne dans `[0, 1)` ; passez des bornes avec unités correspondantes pour échantillonner directement des pourcentages, des durées ou des angles. `integer` exige les deux bornes, `chance` prend une probabilité dans `[0, 1]` et `choose` sélectionne un élément dans une liste ou un tableau non vide.
