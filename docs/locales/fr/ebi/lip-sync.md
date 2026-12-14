# Synchronisation labiale

`mouth()` associe la bouche d’un personnage à la parole, en utilisant les formes de
[Rhubarb Lip Sync](https://github.com/DanielSWolf/rhubarb-lip-sync#mouth-shapes).

## Utiliser les formes de bouche dans les expressions

`mouth()` utilise le mix principal au temps courant. `mouth([1])` utilise la piste
audio 1. `mouth([0, 2])` utilise ces pistes.

Le résultat est l’une des formes suivantes :

| Forme | Exemple | Utilisation |
| --- | --- | --- |
| `A` | <img src="../img/rhubarb/lisa-A.svg" alt="Forme de bouche Rhubarb A, avec lèvres fermées" width="140"> | Bouche fermée pour les sons M, B et P. |
| `B` | <img src="../img/rhubarb/lisa-B.svg" alt="Forme de bouche Rhubarb B, avec dents serrées" width="140"> | Bouche légèrement ouverte avec les dents serrées, utilisée pour la plupart des consonnes et des sons tels que « ee ». |
| `C` | <img src="../img/rhubarb/lisa-C.svg" alt="Forme de bouche Rhubarb C, modérément ouverte" width="140"> | Bouche ouverte pour les voyelles telles que « eh » et « ae ». |
| `D` | <img src="../img/rhubarb/lisa-D.svg" alt="Forme de bouche Rhubarb D, grande ouverte" width="140"> | Bouche grande ouverte pour les voyelles telles que « aa ». |
| `E` | <img src="../img/rhubarb/lisa-E.svg" alt="Forme de bouche Rhubarb E, légèrement arrondie" width="140"> | Bouche légèrement arrondie pour des sons tels que « off » et « bird ». |
| `F` | <img src="../img/rhubarb/lisa-F.svg" alt="Forme de bouche Rhubarb F, avec lèvres pincées" width="140"> | Lèvres pincées pour des sons tels que « you », « show » et « way ». |
| `G` | <img src="../img/rhubarb/lisa-G.svg" alt="Forme de bouche Rhubarb G, avec dents supérieures touchant la lèvre inférieure" width="140"> | Dents supérieures touchant la lèvre inférieure pour les sons F et V. |
| `H` | <img src="../img/rhubarb/lisa-H.svg" alt="Forme de bouche Rhubarb H, avec la langue derrière les dents supérieures" width="140"> | Langue relevée derrière les dents supérieures pour les sons L longs. |
| `X` | <img src="../img/rhubarb/lisa-X.svg" alt="Forme de bouche Rhubarb X, avec lèvres fermées et détendues" width="140"> | Position de repos détendue utilisée pour les pauses dans la parole. |

`A` à `F` sont les formes de base. `G`, `H` et `X` sont des formes
étendues qui peuvent améliorer l’animation lorsque le dessin du personnage les prend en charge.

Utilisez `match` pour associer la forme de bouche à une valeur de propriété. Le cas `_`
couvre les formes restantes.

```ebi
match mouth() {
    case "A" { return 0 }
    case "B" { return 1 }
    case _ { return 2 }
}
```

Pendant qu’un aperçu est encore en cours d’analyse, `mouth()` indique qu’il est en chargement.
L’exportation attend la fin de l’analyse.

Illustrations des formes de bouche par Daniel Wolf.
