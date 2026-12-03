# DataFrames

```ebi-demo-open
bg(Color("#151922"))
type Reading = { label: String, value: Number }
let readings: List<Reading> = [
    {label="A", value=3}, {label="B", value=8}, {label="C", value=13}, {label="D", value=21}
]
let frame = DataFrame(readings)
let kept = frame[frame["value"] >= 8]
let chart = <Histogram values={kept["value"].to_list()} edges={[5, 10, 15, 20, 25]}
    x_scale={LinearScale(domain=[5,25], range=[-150pt,150pt])}
    y_scale={LinearScale(domain=[0,2], range=[74pt,-74pt])} fill="blue3"/>
let caption = <Label position={[0pt, -91pt]}>{len(kept)} readings at or above the cutoff</Label>
<Animation>{caption}</Animation>
chart.create(duration=950ms)
wait(450ms)
chart.uncreate(duration=950ms)
```

Change the cutoff to include more rows in the plot. A DataFrame lets you filter, sort, group, and join a list of records. Call `.to_list()` when you need the rows or a column for a [chart](charts.md).

## Work with rows and columns

| Operation | Use it to |
| --- | --- |
| `df["value"]` | Get a typed column, called a Series. |
| `df.select(["x", "y"])` | Keep specific columns. |
| `df[df["value"] > 0]` | Filter rows with a column comparison. |
| `df.assign(ratio=df["x"] / df["y"])` | Add or replace a column. |
| `df.sort_values("value", ascending=false)` | Sort rows. |
| `df.head(5)`, `df.tail(5)` | Keep the first or last rows. |
| `df.groupby("category").agg({value="sum"})` | Get one result per group. |
| `df.merge(other, on="id", how="left")` | Join frames on a column. |
| `df["value"].mean()`, `.sum()`, `.count()`, `.min()`, `.max()` | Summarize a column. |
| `df["value"].isna()`, `.fillna(0)` | Find or replace missing values. |
| `df.dropna(subset=["value"])` | Remove rows with missing values in selected columns. |

Operations return a new frame. Use literal column names and build masks from the frame you want to filter. For custom queries, use [SQL](data-and-charts.md#sql-queries).
