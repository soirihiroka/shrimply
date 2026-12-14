# DataFrames und SQL

Mit Ebi kannst du typisierte Listen von Records entweder mit
`DataFrame`-Spaltenoperationen oder mit eingebettetem SQL über `query<T>`
transformieren. Beide liefern typisierte Daten, die direkt für
[Diagramme](../elements/charts.md) bereitstehen.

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

Ändere **Minimale Frames**, um den Schwellenwert anzupassen. Rufe
`.to_list()` auf, wenn du Zeilen oder eine Spalte wieder als typisierte `List`
benötigst.

### Zeilen- und Spaltenoperationen

| Operation | Zweck |
| --- | --- |
| `df["value"]` | Eine typisierte Spalte (`Series`) extrahieren. |
| `df.select(["x", "y"])` | Bestimmte Spalten behalten. |
| `df[df["value"] > 0]` | Zeilen mit einer aus `df` erstellten booleschen Maske filtern. |
| `df.assign(ratio=df["x"] / df["y"])` | Eine Spalte hinzufügen oder ersetzen. |
| `df.sort_values("value", ascending=false)` | Zeilen sortieren. |
| `df.head(5)`, `df.tail(5)` | Die ersten oder letzten Zeilen auswählen. |
| `df.groupby("category").agg({value="sum"})` | Zeilen pro Gruppe aggregieren. |
| `df.merge(other, on="id", how="left")` | Frames über eine Schlüsselspalte verknüpfen. |
| `df["value"].mean()`, `.sum()`, `.count()`, `.min()`, `.max()` | Eine Spalte zusammenfassen. |
| `df["value"].isna()`, `.fillna(0)` | Fehlende Werte erkennen oder ersetzen. |
| `df.dropna(subset=["value"])` | Zeilen mit fehlenden Werten in ausgewählten Spalten verwerfen. |

Jede Operation gibt ein neues unveränderliches `DataFrame` zurück. Spaltennamen
müssen Literale sein, und boolesche Masken müssen vom gefilterten Frame selbst
stammen.

## SQL-Abfragen

Verwende `query<T>`, um SQL auf eine oder mehrere typisierte Listen von Records
anzuwenden und eine geprüfte `List<T>` zurückzuerhalten:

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

Ändere **Minimale Wörter**, um die Ergebniszeilen zu filtern. Verwende `{value}`
innerhalb des SQL-Strings, um Parameter sicher zu binden, oder `SqlIdent(name)`,
um einen dynamischen Bezeichner zu quoten. `query<Caption>` prüft, ob die
zurückgegebenen Spalten zu `Caption` passen. Verwende `Option<T>` für
Null-fähige Spalten und `ORDER BY`, wann immer die Zeilenreihenfolge eine Rolle
spielt.
