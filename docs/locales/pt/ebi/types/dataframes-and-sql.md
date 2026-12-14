# DataFrames e SQL

O Ebi permite transformar listas tipadas de registros com operações de coluna
de `DataFrame` ou com SQL incorporado via `query<T>`. Ambos produzem dados
tipados prontos para [Gráficos](../elements/charts.md).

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

Altere **Mínimo de quadros** para ajustar o corte. Chame `.to_list()` quando
precisar das linhas ou de uma coluna de volta como uma `List` tipada.

### Operações de linha e coluna

| Operação | Finalidade |
| --- | --- |
| `df["value"]` | Extrai uma coluna tipada (`Series`). |
| `df.select(["x", "y"])` | Mantém colunas específicas. |
| `df[df["value"] > 0]` | Filtra linhas com uma máscara booleana construída a partir de `df`. |
| `df.assign(ratio=df["x"] / df["y"])` | Adiciona ou substitui uma coluna. |
| `df.sort_values("value", ascending=false)` | Ordena linhas. |
| `df.head(5)`, `df.tail(5)` | Pega as primeiras ou últimas linhas. |
| `df.groupby("category").agg({value="sum"})` | Agrega linhas por grupo. |
| `df.merge(other, on="id", how="left")` | Une quadros em uma coluna-chave. |
| `df["value"].mean()`, `.sum()`, `.count()`, `.min()`, `.max()` | Resume uma coluna. |
| `df["value"].isna()`, `.fillna(0)` | Detecta ou substitui valores ausentes. |
| `df.dropna(subset=["value"])` | Descarta linhas com valores ausentes nas colunas selecionadas. |

Cada operação retorna um novo `DataFrame` imutável. Nomes de coluna devem ser
literais, e máscaras booleanas devem vir do quadro que está sendo filtrado.

## Consultas SQL

Use `query<T>` para executar SQL em uma ou mais listas tipadas de registros e
obter de volta uma `List<T>` verificada:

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

Altere **Mínimo de palavras** para filtrar as linhas do resultado. Use
`{value}` dentro da string SQL para vincular parâmetros com segurança, ou
`SqlIdent(name)` para colocar um identificador dinâmico entre aspas.
`query<Caption>` valida se as colunas retornadas correspondem a `Caption`. Use
`Option<T>` para colunas anuláveis e `ORDER BY` sempre que a ordem das linhas
importar.
