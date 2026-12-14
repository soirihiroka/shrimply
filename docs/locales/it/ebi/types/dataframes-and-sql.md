# DataFrame e SQL

Ebi consente di trasformare liste tipizzate di record tramite operazioni sulle colonne di
`DataFrame` oppure tramite SQL incorporato con `query<T>`. Entrambi producono dati tipizzati pronti per
i [Grafici](../elements/charts.md).

## DataFrame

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

Modifica **Fotogrammi minimi** per regolare la soglia. Chiama `.to_list()` quando ti serve
riottenere le righe o una colonna come `List` tipizzata.

### Operazioni su righe e colonne

| Operazione | Scopo |
| --- | --- |
| `df["value"]` | Estrae una colonna tipizzata (`Series`). |
| `df.select(["x", "y"])` | Mantiene colonne specifiche. |
| `df[df["value"] > 0]` | Filtra le righe con una maschera booleana costruita da `df`. |
| `df.assign(ratio=df["x"] / df["y"])` | Aggiunge o sostituisce una colonna. |
| `df.sort_values("value", ascending=false)` | Ordina le righe. |
| `df.head(5)`, `df.tail(5)` | Prende le prime o le ultime righe. |
| `df.groupby("category").agg({value="sum"})` | Aggrega le righe per gruppo. |
| `df.merge(other, on="id", how="left")` | Unisce i DataFrame su una colonna chiave. |
| `df["value"].mean()`, `.sum()`, `.count()`, `.min()`, `.max()` | Riassume una colonna. |
| `df["value"].isna()`, `.fillna(0)` | Rileva o sostituisce i valori mancanti. |
| `df.dropna(subset=["value"])` | Rimuove le righe con valori mancanti nelle colonne selezionate. |

Ogni operazione restituisce un nuovo `DataFrame` immutabile. I nomi delle colonne devono essere
letterali e le maschere booleane devono provenire dal DataFrame filtrato.

## Query SQL

Usa `query<T>` per eseguire SQL su una o più liste tipizzate di record e ottenere
una `List<T>` verificata:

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

Modifica **Parole minime** per filtrare le righe dei risultati. Usa `{value}` all'interno della
stringa SQL per associare i parametri in modo sicuro, oppure `SqlIdent(name)` per delimitare un identificatore
dinamico. `query<Caption>` verifica che le colonne restituite corrispondano a
`Caption`. Usa `Option<T>` per le colonne che ammettono valori nulli e `ORDER BY` ogni volta che l'ordine
delle righe è rilevante.
