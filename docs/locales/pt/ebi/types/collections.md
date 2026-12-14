# Coleções

Listas e dicionários são persistentes e compartilham armazenamento entre
instantâneos: cada edição retorna um novo valor, enquanto as referências
existentes mantêm seu conteúdo anterior.

`value.len()` e `len(value)` funcionam de forma intercambiável em strings,
listas, arrays, dicionários, objetos/arrays de dados, DataFrames e séries. As
consultas também usam sintaxe de receptor, como `items.get(0)` e `data.keys()`.

## Comprimentos de lista nos tipos

`List<T, N>` descreve uma lista de exatamente `N` elementos. Omitir `N` ou
escrever `_` deixa o comprimento não especificado:

```ebi
let values = [1, 2, 3]                 # List<Number, 3>
let triple: List<Number, 3> = values
let arbitrary: List<Number> = values
let also_arbitrary: List<Number, _> = values
type Pair<T> = List<T, 2>
```

O verificador de tipos impõe comprimentos conhecidos em atribuições, chamadas,
retornos e leituras tipadas. `map`, `scan`, `sort` e `reverse` preservam o
comprimento; `zip` usa o menor comprimento; `concat` soma os comprimentos.

## Operações com listas

Métodos de lista retornam novas listas imutáveis e aceitam callbacks nomeados,
genéricos, com guarda ou anônimos. Por exemplo, `[1, 2].append(3).len()` é
avaliado como `3`.

```ebi-demo
fn square(value: Number): Number { return value * value }
fn positive(value: Number): Bool { return value > 0 }
fn combine(total: Number, value: Number): Number { return total + value }

let values = [-2, 1, 3, 3]
let squares = values.map(square)
let positives = values.filter(positive)
let total = values.fold(0, combine)
let running = values.scan(0, combine)
let distinct = values.sort().unique()
let insertion = distinct.bisect_right(3)
{squares=squares, positives=positives, total=total, running=running,
 distinct=distinct, insertion=insertion}
```

| Método | Comportamento |
| --- | --- |
| `append(v)` / `appendleft(v)` / `pop()` / `popleft()` | Edições no estilo deque em qualquer extremidade de uma lista. |
| `get(index)` / `replace_at(index, value)` | Leitura segura (`Option`) ou substituição imutável de elemento. |
| `map(callback)` / `flat_map(callback)` | Transformam cada item; `flat_map` concatena as listas retornadas. |
| `filter(callback)` | Mantém itens cujo predicado retorna `true`. |
| `reduce(callback)` | Combina a partir do primeiro item (falha em uma lista vazia). |
| `fold(initial, callback)` | Combina a partir de um valor inicial explícito. |
| `scan(initial, callback)` | Retorna o acumulador após cada item (preserva o comprimento). |
| `any` / `all` / `find` / `position` | Predicados com curto-circuito (`find` e `position` retornam `Option`). |
| `enumerate()` / `zip(other)` | Retornam registros `{index, value}` ou `{left, right}` (`zip` para na lista menor). |
| `take(count)` / `drop(count)` / `slice(start=..., end=..., step=...)` | Selecionam sublistas usando as mesmas regras da sintaxe de fatiamento. |
| `reverse()` | Inverte a ordem sem modificar a origem. |
| `sort(key=..., reverse=false)` | Ordenação estável; a função escalar opcional `key` é avaliada uma vez por item. |
| `unique(key=...)` | Mantém a primeira ocorrência de cada chave escalar na ordem de entrada. |
| `bisect_left(value, lo=..., hi=...)` | Índice de inserção antes de chaves iguais em entrada ordenada de forma crescente. |
| `bisect_right(value, lo=..., hi=...)` | Índice de inserção após chaves iguais em entrada ordenada de forma crescente. |

## Fatiamento e arrays

Use `items[start:end:step]` para fatiar uma lista ou `Array<T>`. O fim é
exclusivo, qualquer limite pode ser omitido, limites negativos contam a partir
do fim e um passo negativo percorre para trás. O passo padrão é `1` (um passo
zero é um erro).

```ebi
let items = [0, 1, 2, 3, 4]
let middle = items[1:4]      # [1, 2, 3]
let tail = items[-2:]        # [3, 4]
let every_other = items[::2] # [0, 2, 4]
let reversed = items[::-1]   # [4, 3, 2, 1]
```

Fatias contíguas compartilham armazenamento da coleção. Para `Array<T>`, o
fatiamento opera ao longo do primeiro eixo e preserva as dimensões restantes.

## Dict, Counter, ChainMap e OrderedDict

- **`Dict`** usa chaves de string. Use `with_key(key, value)` e
  `without_key(key)` para editá-lo, `get(key)` para chaves que podem estar
  ausentes (`settings.get("theme").unwrap(Data("light"))`) e `decode<T>` para
  converter `Data` não estruturado em um valor tipado:

```ebi-demo
let settings = {"presentation": {"title": "Daily readings"}}
decode<String>(settings["presentation"]["title"])
```

- **`Counter`** aceita uma lista de strings, uma string (contada por caractere)
  ou um dicionário de contagens com sinal. `Counter.count` retorna `0` para
  chaves ausentes; `Counter.update` e `Counter.subtract` retornam novos
  dicionários; `Counter.total` inclui contagens negativas; `Counter.elements`
  repete chaves com contagens positivas; `Counter.most_common` retorna
  registros `{key, count}` (desempatando na ordem das chaves do dicionário):

```ebi-demo
let counts = Counter(["blue", "red", "blue", "green", "blue", "red"])
let updated = Counter.subtract(counts, ["red", "green"])
Counter.most_common(updated, 2)
```

- **`ChainMap`** pesquisa uma lista de dicionários do primeiro ao último
  (`ChainMap.get`, `ChainMap.flatten`). Use `appendleft` para adicionar uma
  camada de maior prioridade.
- **`OrderedDict`** mantém `keys` e `entries` na ordem de inserção, com
  `OrderedDict.get`, `set`, `remove` e `move_to_end(last=false)` para mover
  uma chave para o início.
