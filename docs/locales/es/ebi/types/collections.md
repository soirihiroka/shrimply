# Colecciones

Las listas y los diccionarios son persistentes y comparten almacenamiento entre instantáneas:
cada edición devuelve un nuevo valor mientras que las referencias existentes conservan su
contenido anterior.

`value.len()` y `len(value)` funcionan indistintamente en cadenas, listas, arreglos,
diccionarios, objetos o arreglos de datos, DataFrames y series. Las consultas también usan
sintaxis de receptor, como `items.get(0)` y `data.keys()`.

## Longitudes de listas en tipos

`List<T, N>` describe una lista de exactamente `N` elementos. Omitir `N` o escribir
`_` deja la longitud sin especificar:

```ebi
let values = [1, 2, 3]                 # List<Number, 3>
let triple: List<Number, 3> = values
let arbitrary: List<Number> = values
let also_arbitrary: List<Number, _> = values
type Pair<T> = List<T, 2>
```

El verificador de tipos exige longitudes conocidas en asignaciones, llamadas, retornos y
lecturas tipadas. `map`, `scan`, `sort` y `reverse` preservan la longitud; `zip` toma
la longitud menor; `concat` suma las longitudes.

## Operaciones de listas

Los métodos de listas devuelven nuevas listas inmutables y aceptan callbacks con nombre, genéricos, con guardas o
anónimos. Por ejemplo, `[1, 2].append(3).len()` evalúa a `3`.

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

| Método | Comportamiento |
| --- | --- |
| `append(v)` / `appendleft(v)` / `pop()` / `popleft()` | Ediciones estilo deque en cualquier extremo de una lista. |
| `get(index)` / `replace_at(index, value)` | Lectura segura (`Option`) o reemplazo inmutable de un elemento. |
| `map(callback)` / `flat_map(callback)` | Transforma cada elemento; `flat_map` concatena las listas devueltas. |
| `filter(callback)` | Conserva los elementos cuyo predicado devuelve `true`. |
| `reduce(callback)` | Combina desde el primer elemento (falla en una lista vacía). |
| `fold(initial, callback)` | Combina a partir de un valor inicial explícito. |
| `scan(initial, callback)` | Devuelve el acumulador después de cada elemento (preserva la longitud). |
| `any` / `all` / `find` / `position` | Predicados con evaluación en cortocircuito (`find` y `position` devuelven `Option`). |
| `enumerate()` / `zip(other)` | Devuelve registros `{index, value}` o `{left, right}` (`zip` se detiene en la lista más corta). |
| `take(count)` / `drop(count)` / `slice(start=..., end=..., step=...)` | Selecciona sublistas usando las mismas reglas que la sintaxis de segmentación. |
| `reverse()` | Invierte el orden sin mutar el origen. |
| `sort(key=..., reverse=false)` | Ordenamiento estable; la función escalar opcional `key` se evalúa una vez por elemento. |
| `unique(key=...)` | Conserva la primera aparición de cada clave escalar en el orden de entrada. |
| `bisect_left(value, lo=..., hi=...)` | Índice de inserción antes de las claves iguales en una entrada ordenada ascendentemente. |
| `bisect_right(value, lo=..., hi=...)` | Índice de inserción después de las claves iguales en una entrada ordenada ascendentemente. |

## Segmentación y arreglos

Usa `items[start:end:step]` para segmentar una lista o un `Array<T>`. El final es
exclusivo, cualquier límite puede omitirse, los límites negativos cuentan desde el final y un
paso negativo avanza hacia atrás. El paso predeterminado es `1` (un paso cero es un
error).

```ebi
let items = [0, 1, 2, 3, 4]
let middle = items[1:4]      # [1, 2, 3]
let tail = items[-2:]        # [3, 4]
let every_other = items[::2] # [0, 2, 4]
let reversed = items[::-1]   # [4, 3, 2, 1]
```

Los segmentos contiguos comparten el almacenamiento de la colección. Para `Array<T>`, la segmentación opera
a lo largo del primer eje y preserva las dimensiones restantes.

## Dict, Counter, ChainMap y OrderedDict

- **`Dict`** usa claves de tipo cadena. Usa `with_key(key, value)` y
  `without_key(key)` para editarlo, `get(key)` para claves que pueden faltar
  (`settings.get("theme").unwrap(Data("light"))`) y `decode<T>` para convertir
  `Data` sin estructura en un valor tipado:

```ebi-demo
let settings = {"presentation": {"title": "Daily readings"}}
decode<String>(settings["presentation"]["title"])
```

- **`Counter`** acepta una lista de cadenas, una cadena (contada por carácter) o
  un diccionario de conteos con signo. `Counter.count` devuelve `0` para las claves ausentes;
  `Counter.update` y `Counter.subtract` devuelven nuevos diccionarios;
  `Counter.total` incluye conteos negativos; `Counter.elements` repite las claves
  con conteos positivos; `Counter.most_common` devuelve registros `{key, count}`
  (desempatando en el orden de claves del diccionario):

```ebi-demo
let counts = Counter(["blue", "red", "blue", "green", "blue", "red"])
let updated = Counter.subtract(counts, ["red", "green"])
Counter.most_common(updated, 2)
```

- **`ChainMap`** busca en una lista de diccionarios del primero al último
  (`ChainMap.get`, `ChainMap.flatten`). Usa `appendleft` para añadir una
  capa de mayor prioridad.
- **`OrderedDict`** mantiene `keys` y `entries` en orden de inserción, con
  `OrderedDict.get`, `set`, `remove` y `move_to_end(last=false)` para mover una
  clave al principio.
