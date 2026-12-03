# Data and charts

Start with typed data, shape it with [SQL queries](#sql-queries) or [DataFrames](dataframes.md), then pass typed lists to [Charts](charts.md).

## Typed records

```ebi
type Sample = { name: String, value: Number }
let samples: List<Sample> = [{name="Morning", value=12}, {name="Afternoon", value=20}]
```

## Dictionaries and unstructured data

```ebi
let settings = {"presentation": {"title": "Daily readings"}}
let title = decode<String>(settings["presentation"]["title"])
```

Use `get` for keys that may be missing and `decode<T>` to convert a value to its expected type.

## SQL queries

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

## Charts and distributions

Go to [Charts](charts.md) to plot query results, DataFrame columns, or lists you write directly in Ebi.
