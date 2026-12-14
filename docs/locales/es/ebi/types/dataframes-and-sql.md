# DataFrames y SQL

Ebi te permite transformar listas tipadas de registros mediante operaciones de columna de `DataFrame`
o SQL integrado a través de `query<T>`. Ambos producen datos tipados listos para
[Gráficos](../elements/charts.md).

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

Cambia **Fotogramas mínimos** para ajustar el umbral. Llama a `.to_list()` cuando necesites
recuperar las filas o una columna como una `List` tipada.

### Operaciones de filas y columnas

| Operación | Propósito |
| --- | --- |
| `df["value"]` | Extrae una columna tipada (`Series`). |
| `df.select(["x", "y"])` | Conserva columnas específicas. |
| `df[df["value"] > 0]` | Filtra filas con una máscara booleana construida a partir de `df`. |
| `df.assign(ratio=df["x"] / df["y"])` | Añade o reemplaza una columna. |
| `df.sort_values("value", ascending=false)` | Ordena las filas. |
| `df.head(5)`, `df.tail(5)` | Toma las primeras o las últimas filas. |
| `df.groupby("category").agg({value="sum"})` | Agrega filas por grupo. |
| `df.merge(other, on="id", how="left")` | Une DataFrames por una columna clave. |
| `df["value"].mean()`, `.sum()`, `.count()`, `.min()`, `.max()` | Resume una columna. |
| `df["value"].isna()`, `.fillna(0)` | Detecta o reemplaza valores faltantes. |
| `df.dropna(subset=["value"])` | Descarta filas con valores faltantes en las columnas seleccionadas. |

Cada operación devuelve un nuevo `DataFrame` inmutable. Los nombres de columna deben ser
literales, y las máscaras booleanas deben provenir del DataFrame que se está filtrando.

## Consultas SQL

Usa `query<T>` para ejecutar SQL sobre una o más listas tipadas de registros y obtener
una `List<T>` verificada:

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

Cambia **Palabras mínimas** para filtrar las filas de resultado. Usa `{value}` dentro de la
cadena SQL para vincular parámetros de forma segura, o `SqlIdent(name)` para entrecomillar un
identificador dinámico. `query<Caption>` valida que las columnas devueltas coincidan con
`Caption`. Usa `Option<T>` para columnas que admiten nulos y `ORDER BY` siempre que
importe el orden de las filas.
