# Collections

Les listes et les dictionnaires sont persistants et partagent leur stockage entre
les instantanés : chaque modification renvoie une nouvelle valeur tandis que les
références existantes conservent leur contenu précédent.

`value.len()` et `len(value)` fonctionnent de manière interchangeable sur les
chaînes, les listes, les tableaux, les dictionnaires, les objets/tableaux de
données, les DataFrames et les séries. Les recherches utilisent également la
syntaxe à récepteur, comme `items.get(0)` et `data.keys()`.

## Longueurs de listes dans les types

`List<T, N>` décrit une liste contenant exactement `N` éléments. Omettre `N` ou
écrire `_` laisse la longueur non spécifiée :

```ebi
let values = [1, 2, 3]                 # List<Number, 3>
let triple: List<Number, 3> = values
let arbitrary: List<Number> = values
let also_arbitrary: List<Number, _> = values
type Pair<T> = List<T, 2>
```

Le vérificateur de types applique les longueurs connues lors des affectations,
des appels, des retours et des lectures typées. `map`, `scan`, `sort` et
`reverse` préservent la longueur ; `zip` prend la longueur la plus courte ;
`concat` additionne les longueurs.

## Opérations sur les listes

Les méthodes de liste renvoient de nouvelles listes immuables et acceptent des
fonctions de rappel nommées, génériques, gardées ou anonymes. Par exemple,
`[1, 2].append(3).len()` s’évalue à `3`.

```ebi-demo
fn square(value: Number): Number { return value * value }
fn positive(value: Number): Bool { return value > 0 }
fn combine(total: Number, value: Number): Number { return total + value }

let values = [-2, 1, 3, 3]
let squares = values.map(square)
let positives = values.filter(positive)
let total = values.fold(0, combine)
let running = values.scan(0, combine)
let distinct = values.sort().unique()
let insertion = distinct.bisect_right(3)
{squares=squares, positives=positives, total=total, running=running,
 distinct=distinct, insertion=insertion}
```

| Méthode | Comportement |
| --- | --- |
| `append(v)` / `appendleft(v)` / `pop()` / `popleft()` | Modifications de type file double-entrée à chaque extrémité d’une liste. |
| `get(index)` / `replace_at(index, value)` | Lecture sûre (`Option`) ou remplacement immuable d’un élément. |
| `map(callback)` / `flat_map(callback)` | Transforme chaque élément ; `flat_map` concatène les listes renvoyées. |
| `filter(callback)` | Conserve les éléments dont le prédicat renvoie `true`. |
| `reduce(callback)` | Combine à partir du premier élément (échoue sur une liste vide). |
| `fold(initial, callback)` | Combine à partir d’une valeur initiale explicite. |
| `scan(initial, callback)` | Renvoie l’accumulateur après chaque élément (préserve la longueur). |
| `any` / `all` / `find` / `position` | Prédicats à court-circuit (`find` et `position` renvoient `Option`). |
| `enumerate()` / `zip(other)` | Renvoie des enregistrements `{index, value}` ou `{left, right}` (`zip` s’arrête à la liste la plus courte). |
| `take(count)` / `drop(count)` / `slice(start=..., end=..., step=...)` | Sélectionne des sous-listes selon les mêmes règles que la syntaxe de tranche. |
| `reverse()` | Inverse l’ordre sans modifier la source. |
| `sort(key=..., reverse=false)` | Tri stable ; la fonction scalaire optionnelle `key` est évaluée une fois par élément. |
| `unique(key=...)` | Conserve la première occurrence de chaque clé scalaire dans l’ordre d’entrée. |
| `bisect_left(value, lo=..., hi=...)` | Indice d’insertion avant les clés égales dans une entrée triée par ordre croissant. |
| `bisect_right(value, lo=..., hi=...)` | Indice d’insertion après les clés égales dans une entrée triée par ordre croissant. |

## Tranchage et tableaux

Utilisez `items[start:end:step]` pour trancher une liste ou un `Array<T>`. La
borne de fin est exclusive, n’importe quelle borne peut être omise, les bornes
négatives comptent à partir de la fin et un pas négatif parcourt à rebours. Le
pas par défaut est `1` (un pas nul constitue une erreur).

```ebi
let items = [0, 1, 2, 3, 4]
let middle = items[1:4]      # [1, 2, 3]
let tail = items[-2:]        # [3, 4]
let every_other = items[::2] # [0, 2, 4]
let reversed = items[::-1]   # [4, 3, 2, 1]
```

Les tranches contiguës partagent le stockage de la collection. Pour `Array<T>`,
le tranchage opère le long du premier axe et préserve les dimensions restantes.

## Dict, Counter, ChainMap et OrderedDict

- **`Dict`** utilise des clés de type chaîne. Utilisez `with_key(key, value)` et
  `without_key(key)` pour le modifier, `get(key)` pour les clés pouvant être
  absentes (`settings.get("theme").unwrap(Data("light"))`), et `decode<T>` pour
  convertir des `Data` non structurées en une valeur typée :

```ebi-demo
let settings = {"presentation": {"title": "Daily readings"}}
decode<String>(settings["presentation"]["title"])
```

- **`Counter`** accepte une liste de chaînes, une chaîne (comptée par
  caractère) ou un dictionnaire de décomptes signés. `Counter.count` renvoie `0`
  pour les clés absentes ; `Counter.update` et `Counter.subtract` renvoient de
  nouveaux dictionnaires ; `Counter.total` inclut les décomptes négatifs ;
  `Counter.elements` répète les clés ayant des décomptes positifs ;
  `Counter.most_common` renvoie des enregistrements `{key, count}` (en
  départageant les égalités selon l’ordre des clés du dictionnaire) :

```ebi-demo
let counts = Counter(["blue", "red", "blue", "green", "blue", "red"])
let updated = Counter.subtract(counts, ["red", "green"])
Counter.most_common(updated, 2)
```

- **`ChainMap`** parcourt une liste de dictionnaires du premier au dernier
  (`ChainMap.get`, `ChainMap.flatten`). Utilisez `appendleft` pour ajouter une
  couche de priorité supérieure.
- **`OrderedDict`** conserve `keys` et `entries` dans l’ordre d’insertion, avec
  `OrderedDict.get`, `set`, `remove`, et `move_to_end(last=false)` pour déplacer
  une clé au début.
