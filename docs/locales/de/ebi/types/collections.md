# Sammlungen

Listen und Dictionaries sind persistent und teilen sich den Speicher zwischen
Schnappschüssen: Jede Änderung gibt einen neuen Wert zurück, während bestehende
Referenzen ihren bisherigen Inhalt behalten.

`value.len()` und `len(value)` funktionieren gleichermaßen für Strings, Listen,
Arrays, Dictionaries, Datenobjekte/-arrays, DataFrames und Series.
Nachschlagevorgänge verwenden ebenfalls die Receiver-Syntax, wie etwa
`items.get(0)` und `data.keys()`.

## Listenlängen in Typen

`List<T, N>` beschreibt eine Liste mit genau `N` Elementen. Wenn du `N`
weglässt oder `_` schreibst, bleibt die Länge unspezifiziert:

```ebi
let values = [1, 2, 3]                 # List<Number, 3>
let triple: List<Number, 3> = values
let arbitrary: List<Number> = values
let also_arbitrary: List<Number, _> = values
type Pair<T> = List<T, 2>
```

Der Typprüfer erzwingt bekannte Längen bei Zuweisungen, Aufrufen, Rückgabewerten
und typisierten Lesezugriffen. `map`, `scan`, `sort` und `reverse` erhalten die
Länge; `zip` übernimmt die kürzere Länge; `concat` addiert die Längen.

## Listenoperationen

Listenmethoden geben neue unveränderliche Listen zurück und akzeptieren
benannte, generische, mit Guards versehene oder anonyme Callbacks. Zum Beispiel
wertet sich `[1, 2].append(3).len()` zu `3` aus.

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

| Methode | Verhalten |
| --- | --- |
| `append(v)` / `appendleft(v)` / `pop()` / `popleft()` | Deque-artige Änderungen an beiden Enden einer Liste. |
| `get(index)` / `replace_at(index, value)` | Sicheres Lesen (`Option`) oder unveränderliches Ersetzen eines Elements. |
| `map(callback)` / `flat_map(callback)` | Jedes Element transformieren; `flat_map` verkettet zurückgegebene Listen. |
| `filter(callback)` | Elemente behalten, deren Prädikat `true` zurückgibt. |
| `reduce(callback)` | Ab dem ersten Element kombinieren (schlägt bei einer leeren Liste fehl). |
| `fold(initial, callback)` | Ausgehend von einem expliziten Anfangswert kombinieren. |
| `scan(initial, callback)` | Den Akkumulator nach jedem Element zurückgeben (erhält die Länge). |
| `any` / `all` / `find` / `position` | Kurzschließende Prädikate (`find` und `position` geben `Option` zurück). |
| `enumerate()` / `zip(other)` | `{index, value}`- oder `{left, right}`-Records zurückgeben (`zip` stoppt bei der kürzeren Liste). |
| `take(count)` / `drop(count)` / `slice(start=..., end=..., step=...)` | Teillisten nach denselben Regeln wie bei der Slice-Syntax auswählen. |
| `reverse()` | Reihenfolge umkehren, ohne die Quelle zu verändern. |
| `sort(key=..., reverse=false)` | Stabiles Sortieren; eine optionale skalare `key`-Funktion wird einmal pro Element ausgewertet. |
| `unique(key=...)` | Das erste Vorkommen jedes skalaren Schlüssels in Eingabereihenfolge behalten. |
| `bisect_left(value, lo=..., hi=...)` | Einfügeindex vor gleichen Schlüsseln in aufsteigend sortierter Eingabe. |
| `bisect_right(value, lo=..., hi=...)` | Einfügeindex nach gleichen Schlüsseln in aufsteigend sortierter Eingabe. |

## Slicing und Arrays

Verwende `items[start:end:step]`, um ein Slice einer Liste oder eines `Array<T>`
zu bilden. Das Ende ist exklusiv, jede Grenze kann weggelassen werden, negative
Grenzen zählen vom Ende aus und ein negativer Schritt läuft rückwärts. Der
Standardschritt ist `1` (ein Schritt von `0` ist ein Fehler).

```ebi
let items = [0, 1, 2, 3, 4]
let middle = items[1:4]      # [1, 2, 3]
let tail = items[-2:]        # [3, 4]
let every_other = items[::2] # [0, 2, 4]
let reversed = items[::-1]   # [4, 3, 2, 1]
```

Zusammenhängende Slices teilen sich den Speicher der Sammlung. Bei `Array<T>`
wirkt das Slicing entlang der ersten Achse und erhält die übrigen Dimensionen.

## Dict, Counter, ChainMap und OrderedDict

- **`Dict`** verwendet String-Schlüssel. Verwende `with_key(key, value)` und
  `without_key(key)` zum Bearbeiten, `get(key)` für möglicherweise fehlende
  Schlüssel (`settings.get("theme").unwrap(Data("light"))`) und `decode<T>`, um
  unstrukturierte `Data` in einen typisierten Wert umzuwandeln:

```ebi-demo
let settings = {"presentation": {"title": "Daily readings"}}
decode<String>(settings["presentation"]["title"])
```

- **`Counter`** akzeptiert eine Liste von Strings, einen String (zeichenweise
  gezählt) oder ein Dictionary mit vorzeichenbehafteten Zählwerten.
  `Counter.count` gibt `0` für fehlende Schlüssel zurück; `Counter.update` und
  `Counter.subtract` geben neue Dictionaries zurück; `Counter.total` schließt
  negative Zählwerte ein; `Counter.elements` wiederholt Schlüssel mit positiven
  Zählwerten; `Counter.most_common` gibt `{key, count}`-Records zurück (bei
  Gleichstand entscheidet die Schlüsselreihenfolge im Dictionary):

```ebi-demo
let counts = Counter(["blue", "red", "blue", "green", "blue", "red"])
let updated = Counter.subtract(counts, ["red", "green"])
Counter.most_common(updated, 2)
```

- **`ChainMap`** durchsucht eine Liste von Dictionaries von vorn nach hinten
  (`ChainMap.get`, `ChainMap.flatten`). Verwende `appendleft`, um eine Ebene
  mit höherer Priorität hinzuzufügen.
- **`OrderedDict`** behält `keys` und `entries` in Einfügereihenfolge bei und
  bietet `OrderedDict.get`, `set`, `remove` sowie `move_to_end(last=false)`, um
  einen Schlüssel nach vorn zu verschieben.
