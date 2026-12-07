# Collections

Lists and dictionaries are persistent and share storage between snapshots:
every edit returns a new value while existing references keep their previous
contents.

`value.len()` and `len(value)` work interchangeably on strings, lists, arrays,
dictionaries, data objects/arrays, DataFrames, and series. Lookups also use
receiver syntax, such as `items.get(0)` and `data.keys()`.

## List lengths in types

`List<T, N>` describes a list of exactly `N` elements. Omitting `N` or writing
`_` leaves the length unspecified:

```ebi
let values = [1, 2, 3]                 # List<Number, 3>
let triple: List<Number, 3> = values
let arbitrary: List<Number> = values
let also_arbitrary: List<Number, _> = values
type Pair<T> = List<T, 2>
```

The type checker enforces known lengths across assignments, calls, returns, and
typed reads. `map`, `scan`, `sort`, and `reverse` preserve length; `zip` takes
the shorter length; `concat` adds lengths.

## List operations

List methods return new immutable lists and accept named, generic, guarded, or
anonymous callbacks. For example, `[1, 2].append(3).len()` evaluates to `3`.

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

| Method | Behavior |
| --- | --- |
| `append(v)` / `appendleft(v)` / `pop()` / `popleft()` | Deque-style edits at either end of a list. |
| `get(index)` / `replace_at(index, value)` | Safe read (`Option`) or immutable element replacement. |
| `map(callback)` / `flat_map(callback)` | Transform each item; `flat_map` concatenates returned lists. |
| `filter(callback)` | Keep items whose predicate returns `true`. |
| `reduce(callback)` | Combine from the first item (fails on an empty list). |
| `fold(initial, callback)` | Combine from an explicit initial value. |
| `scan(initial, callback)` | Return the accumulator after each item (preserves length). |
| `any` / `all` / `find` / `position` | Short-circuiting predicates (`find` and `position` return `Option`). |
| `enumerate()` / `zip(other)` | Return `{index, value}` or `{left, right}` records (`zip` stops at the shorter list). |
| `take(count)` / `drop(count)` / `slice(start=..., end=..., step=...)` | Select sublists using the same rules as slice syntax. |
| `reverse()` | Reverse order without mutating the source. |
| `sort(key=..., reverse=false)` | Stable sort; optional scalar `key` function is evaluated once per item. |
| `unique(key=...)` | Keep each scalar key's first occurrence in input order. |
| `bisect_left(value, lo=..., hi=...)` | Insertion index before equal keys in ascending sorted input. |
| `bisect_right(value, lo=..., hi=...)` | Insertion index after equal keys in ascending sorted input. |

## Slicing and arrays

Use `items[start:end:step]` to slice a list or `Array<T>`. The end is
exclusive, any bound can be omitted, negative bounds count from the end, and a
negative step walks backward. The default step is `1` (a zero step is an
error).

```ebi
let items = [0, 1, 2, 3, 4]
let middle = items[1:4]      # [1, 2, 3]
let tail = items[-2:]        # [3, 4]
let every_other = items[::2] # [0, 2, 4]
let reversed = items[::-1]   # [4, 3, 2, 1]
```

Contiguous slices share collection storage. For `Array<T>`, slicing operates
along the first axis and preserves remaining dimensions.

## Dict, Counter, ChainMap, and OrderedDict

- **`Dict`** uses string keys. Use `with_key(key, value)` and
  `without_key(key)` to edit it, `get(key)` for keys that may be missing
  (`settings.get("theme").unwrap(Data("light"))`), and `decode<T>` to convert
  unstructured `Data` into a typed value:

```ebi-demo
let settings = {"presentation": {"title": "Daily readings"}}
decode<String>(settings["presentation"]["title"])
```

- **`Counter`** accepts a list of strings, a string (counted by character), or
  a dictionary of signed counts. `Counter.count` returns `0` for missing keys;
  `Counter.update` and `Counter.subtract` return new dictionaries;
  `Counter.total` includes negative counts; `Counter.elements` repeats keys
  with positive counts; `Counter.most_common` returns `{key, count}` records
  (breaking ties in dictionary key order):

```ebi-demo
let counts = Counter(["blue", "red", "blue", "green", "blue", "red"])
let updated = Counter.subtract(counts, ["red", "green"])
Counter.most_common(updated, 2)
```

- **`ChainMap`** searches a list of dictionaries from first to last
  (`ChainMap.get`, `ChainMap.flatten`). Use `appendleft` to add a
  higher-priority layer.
- **`OrderedDict`** keeps insertion-ordered `keys` and `entries`, with
  `OrderedDict.get`, `set`, `remove`, and `move_to_end(last=false)` to move a
  key to the front.
