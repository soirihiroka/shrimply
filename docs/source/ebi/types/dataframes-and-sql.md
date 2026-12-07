# DataFrames and SQL

Ebi lets you transform typed lists of records with either `DataFrame` column
operations or embedded SQL via `query<T>`. Both produce typed data ready for
[Charts](../elements/charts.md).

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

Change **Minimum Frames** to adjust the cutoff. Call `.to_list()` when you need
rows or a column back as a typed `List`.

### Row and column operations

| Operation | Purpose |
| --- | --- |
| `df["value"]` | Extract a typed column (`Series`). |
| `df.select(["x", "y"])` | Keep specific columns. |
| `df[df["value"] > 0]` | Filter rows with a boolean mask built from `df`. |
| `df.assign(ratio=df["x"] / df["y"])` | Add or replace a column. |
| `df.sort_values("value", ascending=false)` | Sort rows. |
| `df.head(5)`, `df.tail(5)` | Take the first or last rows. |
| `df.groupby("category").agg({value="sum"})` | Aggregate rows per group. |
| `df.merge(other, on="id", how="left")` | Join frames on a key column. |
| `df["value"].mean()`, `.sum()`, `.count()`, `.min()`, `.max()` | Summarize a column. |
| `df["value"].isna()`, `.fillna(0)` | Detect or replace missing values. |
| `df.dropna(subset=["value"])` | Drop rows with missing values in selected columns. |

Every operation returns a new immutable `DataFrame`. Column names must be
literals, and boolean masks must come from the frame being filtered.

## SQL queries

Use `query<T>` to run SQL against one or more typed lists of records and get
back a checked `List<T>`:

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

Change **Minimum Words** to filter the result rows. Use `{value}` inside the
SQL string to bind parameters safely, or `SqlIdent(name)` to quote a dynamic
identifier. `query<Caption>` validates that the returned columns match
`Caption`. Use `Option<T>` for nullable columns and `ORDER BY` whenever row
order matters.
