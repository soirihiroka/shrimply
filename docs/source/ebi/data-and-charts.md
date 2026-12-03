# Data and charts

Use `read<T>` to load data. Shape it with [SQL queries](#sql-queries) or [DataFrames](dataframes.md), then pass typed lists to [Charts](charts.md).

## Reading data files

```ebi
type Sample = { name: String, value: Number }
let samples = read<List<Sample>>("samples.csv")
```

Paths are relative to the Ebi file. Saving a watched file reloads the scene.

| File | Read it as |
| --- | --- |
| CSV | A list of records whose fields match the headers. Use `Option<T>` for empty cells. |
| JSON, TOML, YAML | A typed record or list, or a `Dict` for mixed values. |
| NPY, NPZ | Numeric or boolean arrays. For NPZ, use a record whose fields match the array names. |
| Plain text | `read<String>("notes.txt")`. |

## Dictionaries and unstructured data

```ebi
let settings = read<Dict>("settings.yaml")
let title = decode<String>(settings["presentation"]["title"])
```

Use `get` for keys that may be missing and `decode<T>` to convert a value to its expected type.

## SQL queries

```ebi-demo-open
bg(Color("#151922"))
type Reading = { label: String, amount: Number }
let rows: List<Reading> = [
    {label="A", amount=8}, {label="B", amount=15}, {label="C", amount=23}
]
let minimum = 10
let selected = query<Reading>(
    "SELECT label, amount FROM readings WHERE amount >= {minimum} ORDER BY amount",
    tables={readings=rows},
)
let found = <Label font_size={32pt}>{len(selected)} readings kept</Label>
<Animation>{found}</Animation>
found.scale_to(1.12, duration=800ms, ease="smootherstep")
found.scale_to(1, duration=800ms, ease="smootherstep")
```

Change `minimum` and rerun the query. Use `{value}` in the SQL string to bind a value, or `SqlIdent(name)` to quote an identifier. `query<Reading>` checks the result columns against `Reading`. Use `Option<T>` for nullable results and `ORDER BY` when the order matters.

## Charts and distributions

Go to [Charts](charts.md) to plot query results, DataFrame columns, or lists you write directly in Ebi.
