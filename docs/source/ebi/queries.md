# SQL queries

Query lists of records and use the typed results in your scene.

```ebi-demo-open
type Reading = { label: String, amount: Number }
let rows: List<Reading> = [
    {label="A", amount=8}, {label="B", amount=15}, {label="C", amount=23}
]
let minimum = 10
let selected = query<Reading>(
    "SELECT label, amount FROM readings WHERE amount >= {minimum} ORDER BY amount",
    tables={readings=rows},
)
let found = <Text font_size={32pt}>{len(selected)} readings kept</Text>
found
found.scale_to(1.12, duration=800ms, ease="smootherstep")
found.scale_to(1, duration=800ms, ease="smootherstep")
```

Change `minimum` and rerun the query. Use `{value}` in the SQL string to bind a value, or `SqlIdent(name)` to quote an identifier. `query<Reading>` checks the result columns against `Reading`. Use `Option<T>` for nullable results and `ORDER BY` when the order matters.

Use [Charts](charts.md) to plot query results, or [DataFrames](dataframes.md) for column operations.
