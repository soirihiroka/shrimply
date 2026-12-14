# DataFrames et SQL

Ebi vous permet de transformer des listes typées d’enregistrements soit avec les
opérations sur les colonnes de `DataFrame`, soit avec du SQL intégré via
`query<T>`. Les deux produisent des données typées prêtes pour les
[Graphiques](../elements/charts.md).

## DataFrames

```ebi-demo
type Shot = { name: String, frames: Number }
let shots: List<Shot> = [
    {name="Wide shot", frames=120},
    {name="Cutaway", frames=36},
    {name="Close-up", frames=72},
    {name="End card", frames=48}
]
let frame = DataFrame(shots)
let minimum_frames = reflect(48)
frame[frame["frames"] >= minimum_frames].sort_values("frames", ascending=false)
```

Modifiez **Nombre minimal d’images** pour ajuster le seuil. Appelez `.to_list()`
lorsque vous avez besoin de récupérer des lignes ou une colonne sous forme
d’une `List` typée.

### Opérations sur les lignes et les colonnes

| Opération | Rôle |
| --- | --- |
| `df["value"]` | Extrait une colonne typée (`Series`). |
| `df.select(["x", "y"])` | Conserve des colonnes spécifiques. |
| `df[df["value"] > 0]` | Filtre les lignes à l’aide d’un masque booléen construit à partir de `df`. |
| `df.assign(ratio=df["x"] / df["y"])` | Ajoute ou remplace une colonne. |
| `df.sort_values("value", ascending=false)` | Trie les lignes. |
| `df.head(5)`, `df.tail(5)` | Prend les premières ou dernières lignes. |
| `df.groupby("category").agg({value="sum"})` | Agrège les lignes par groupe. |
| `df.merge(other, on="id", how="left")` | Joint des DataFrames sur une colonne clé. |
| `df["value"].mean()`, `.sum()`, `.count()`, `.min()`, `.max()` | Résume une colonne. |
| `df["value"].isna()`, `.fillna(0)` | Détecte ou remplace les valeurs manquantes. |
| `df.dropna(subset=["value"])` | Supprime les lignes contenant des valeurs manquantes dans les colonnes sélectionnées. |

Chaque opération renvoie un nouveau `DataFrame` immuable. Les noms de colonnes
doivent être des littéraux et les masques booléens doivent provenir du DataFrame
filtré.

## Requêtes SQL

Utilisez `query<T>` pour exécuter du SQL sur une ou plusieurs listes typées
d’enregistrements et récupérer une `List<T>` vérifiée :

```ebi-demo
type Caption = { speaker: String, words: Number }
let captions: List<Caption> = [
    {speaker="Narrator", words=8},
    {speaker="Guest", words=15},
    {speaker="Host", words=23}
]
let minimum_words = reflect(10)
query<Caption>(
    "SELECT speaker, words FROM captions WHERE words >= {minimum_words} ORDER BY words",
    tables={captions=captions},
)
```

Modifiez **Nombre minimal de mots** pour filtrer les lignes de résultat. Utilisez
`{value}` dans la chaîne SQL pour lier des paramètres en toute sécurité, ou
`SqlIdent(name)` pour mettre entre guillemets un identifiant dynamique.
`query<Caption>` vérifie que les colonnes renvoyées correspondent à `Caption`.
Utilisez `Option<T>` pour les colonnes nullables et `ORDER BY` dès que l’ordre
des lignes importe.
