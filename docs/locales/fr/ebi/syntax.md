# Syntaxe

## Instructions, blocs et commentaires

* Les blocs utilisent des accolades `{ ... }`. L’indentation est purement cosmétique.
* Terminez une instruction par un point-virgule ou par un saut de ligne lorsque le jeton suivant ne peut pas la prolonger. Une nouvelle ligne commençant par `(` ou `[` prolonge un appel ou une expression d’indexation ; utilisez un point-virgule pour y démarrer une instruction distincte.
* Gardez la valeur de retour sur la même ligne que `return`, ou ouvrez une parenthèse sur cette ligne pour une valeur sur plusieurs lignes. Un `return` seul produit `Unit`.
* Les commentaires commencent par `#` en dehors des chaînes et s’étendent jusqu’à la fin de la ligne (les couleurs hexadécimales doivent être entre guillemets : `Color("#3584e4")`). Les lignes consécutives commençant par `#` ou `##` au-dessus d’une fonction deviennent la [documentation de la fonction](functions.md#function-documentation).
* Les arguments nommés et les valeurs d’enregistrement utilisent `=` (`wait(duration=1s)`, `{ field = value }`). Les deux-points déclarent les types (`name: Type`) et séparent les entrées de dictionnaire (`{"key": value}`).
* Dans les signatures, `?` indique un argument optionnel (`name?: String`).
* `"home" / "user"` joint des segments de chemin selon les règles de chemin de la plateforme hôte (`"home/user"` sous Unix, `home\user` sous Windows).

## Conditions

Utilisez `if ready { ... }` ou `if (ready) { ... }`, et enchaînez les branches avec `else if`. Utilisez `ready ? 1 : 0` pour choisir une valeur ; seule la branche sélectionnée est exécutée. Les conditions imbriquées telles que `a ? 1 : b ? 2 : 3` se regroupent comme `a ? 1 : (b ? 2 : 3)`.

## Instructions match

Utilisez `match` pour effectuer un branchement sur une chaîne ou une valeur d’énumération. Chaque `case` possède un bloc, et seul le bloc correspondant est exécuté. Les variantes d’énumération lient leurs données associées avec `case Variant(binding) { ... }`. Utilisez un `case _` final pour toutes les valeurs restantes ; pour un `String` sans restriction, un cas de repli est obligatoire.

```ebi-demo
fn priority(status: String): Number {
    match status {
        case "urgent" { return 0 }
        case "normal" { return 1 }
        case _ { return 2 }
    }
}
priority("urgent")
```

## Boucles et modules

* `for item in collection { ... }` et `repeat count { ... }` exécutent des boucles de préparation bornées. La récursivité est rejetée.
* `import` résout les modules relativement au module courant et vérifie l’absence de cycles. Les modules importés ne jouent jamais d’animations automatiquement.

## Syntaxe des balises XML

Une balise XML appelle n’importe quelle fonction — des [éléments](elements.md) intégrés ou des [fonctions](functions.md) définies par l’utilisateur — avec des arguments nommés. La fonction peut renvoyer n’importe quel type.

```ebi-demo
fn badge(numeric: Number, mode: "short" | "long", label: String, active: Bool): String {
    return "{label} {numeric} {mode} {active}"
}

<badge numeric-1 mode-short label="Take" active />
```

* Un attribut `active` seul fournit `true` ; omettre un argument `Bool` fournit `false`. Utilisez `active={expression}` pour une valeur calculée.
* Un argument numérique peut utiliser `numeric-1`, `numeric--1` pour les valeurs négatives, ou une unité telle que `width-24pt`.
* Un choix d’union de littéraux de chaîne peut utiliser `mode-short`. Pour un `String` sans restriction, écrivez `label="Take"`.
* Les utilitaires de style correspondent aux mêmes noms de paramètres — par exemple, `w-24` fournit un argument `width` en points.

Le contenu imbriqué entre les balises est transmis en tant que liste `children`. Le texte brut dans une liste d’éléments devient un élément `Text` ; entourez une expression de chaîne entre accolades (`{"hello"}`) pour passer une valeur `String` à la place. Les fonctions génériques infèrent leurs arguments de type à partir des arguments et des enfants, ou acceptent des arguments de type explicites sur la balise :

```ebi-demo
fn collect<T>(children: List<T>): List<T> { return children }
fn identity<T>(value: T): T { return value }

<collect>
    <identity<Number> value-3 />
    {4}
</collect>
```

Une fonction enfant en ligne peut renvoyer un élément fixe doté de propriétés animées. Passez ces valeurs en tant que paramètres `sig` et utilisez-les sur les propriétés de l’enfant.
