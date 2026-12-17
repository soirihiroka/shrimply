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
[Shaders GPU](graphics/shaders.md).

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
