# Collezioni

Liste e dizionari sono persistenti e condividono l'archiviazione tra gli snapshot:
ogni modifica restituisce un nuovo valore mentre i riferimenti esistenti mantengono i contenuti
precedenti.

`value.len()` e `len(value)` funzionano in modo intercambiabile su stringhe, liste, array,
dizionari, oggetti/array di dati, DataFrame e serie. Anche le ricerche utilizzano la sintassi
con ricevitore, come `items.get(0)` e `data.keys()`.

## Lunghezze delle liste nei tipi

`List<T, N>` descrive una lista di esattamente `N` elementi. Omettendo `N` o scrivendo
`_`, la lunghezza rimane non specificata:

```ebi
let values = [1, 2, 3]                 # List<Number, 3>
let triple: List<Number, 3> = values
let arbitrary: List<Number> = values
let also_arbitrary: List<Number, _> = values
type Pair<T> = List<T, 2>
```

Il type checker verifica le lunghezze note tra assegnazioni, chiamate, valori restituiti e
letture tipizzate. `map`, `scan`, `sort` e `reverse` preservano la lunghezza; `zip` assume
la lunghezza minore; `concat` somma le lunghezze.

## Operazioni sulle liste

I metodi delle liste restituiscono nuove liste immutabili e accettano callback con nome, generiche,
con guardia o anonime. Ad esempio, `[1, 2].append(3).len()` restituisce `3`.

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

| Metodo | Comportamento |
| --- | --- |
| `append(v)` / `appendleft(v)` / `pop()` / `popleft()` | Modifiche in stile deque a entrambe le estremità di una lista. |
| `get(index)` / `replace_at(index, value)` | Lettura sicura (`Option`) o sostituzione immutabile di un elemento. |
| `map(callback)` / `flat_map(callback)` | Trasforma ogni elemento; `flat_map` concatena le liste restituite. |
| `filter(callback)` | Mantiene gli elementi il cui predicato restituisce `true`. |
| `reduce(callback)` | Combina a partire dal primo elemento (fallisce su una lista vuota). |
| `fold(initial, callback)` | Combina a partire da un valore iniziale esplicito. |
| `scan(initial, callback)` | Restituisce l'accumulatore dopo ogni elemento (preserva la lunghezza). |
| `any` / `all` / `find` / `position` | Predicati con cortocircuito (`find` e `position` restituiscono `Option`). |
| `enumerate()` / `zip(other)` | Restituiscono record `{index, value}` o `{left, right}` (`zip` si ferma alla lista più corta). |
| `take(count)` / `drop(count)` / `slice(start=..., end=..., step=...)` | Selezionano sottoliste usando le stesse regole della sintassi di slicing. |
| `reverse()` | Inverte l'ordine senza mutare l'origine. |
| `sort(key=..., reverse=false)` | Ordinamento stabile; la funzione scalare opzionale `key` viene valutata una volta per elemento. |
| `unique(key=...)` | Mantiene la prima occorrenza di ciascuna chiave scalare nell'ordine di input. |
| `bisect_left(value, lo=..., hi=...)` | Indice di inserimento prima delle chiavi uguali in un input ordinato in senso crescente. |
| `bisect_right(value, lo=..., hi=...)` | Indice di inserimento dopo le chiavi uguali in un input ordinato in senso crescente. |

## Slicing e array

Usa `items[start:end:step]` per eseguire lo slicing di una lista o di un `Array<T>`. La fine è
esclusiva, qualsiasi estremo può essere omesso, gli estremi negativi contano dalla fine e un
passo negativo procede all'indietro. Il passo predefinito è `1` (un passo uguale a zero produce un
errore).

```ebi
let items = [0, 1, 2, 3, 4]
let middle = items[1:4]      # [1, 2, 3]
let tail = items[-2:]        # [3, 4]
let every_other = items[::2] # [0, 2, 4]
let reversed = items[::-1]   # [4, 3, 2, 1]
```

Gli slice contigui condividono l'archiviazione della collezione. Per `Array<T>`, lo slicing opera
lungo il primo asse e preserva le dimensioni rimanenti.

## Dict, Counter, ChainMap e OrderedDict

- **`Dict`** utilizza chiavi di tipo stringa. Usa `with_key(key, value)` e
  `without_key(key)` per modificarlo, `get(key)` per le chiavi che potrebbero mancare
  (`settings.get("theme").unwrap(Data("light"))`) e `decode<T>` per convertire
  `Data` non strutturato in un valore tipizzato:

```ebi-demo
let settings = {"presentation": {"title": "Daily readings"}}
decode<String>(settings["presentation"]["title"])
```

- **`Counter`** accetta una lista di stringhe, una stringa (contata per carattere) o
  un dizionario di conteggi con segno. `Counter.count` restituisce `0` per le chiavi mancanti;
  `Counter.update` e `Counter.subtract` restituiscono nuovi dizionari;
  `Counter.total` include i conteggi negativi; `Counter.elements` ripete le chiavi
  con conteggi positivi; `Counter.most_common` restituisce record `{key, count}`
  (risolvendo i pareggi nell'ordine delle chiavi del dizionario):

```ebi-demo
let counts = Counter(["blue", "red", "blue", "green", "blue", "red"])
let updated = Counter.subtract(counts, ["red", "green"])
Counter.most_common(updated, 2)
```

- **`ChainMap`** cerca in una lista di dizionari dal primo all'ultimo
  (`ChainMap.get`, `ChainMap.flatten`). Usa `appendleft` per aggiungere un
  livello con priorità più alta.
- **`OrderedDict`** mantiene `keys` ed `entries` ordinati per inserimento, con
  `OrderedDict.get`, `set`, `remove` e `move_to_end(last=false)` per spostare una
  chiave all'inizio.
