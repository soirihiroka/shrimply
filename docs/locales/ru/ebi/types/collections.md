# Коллекции

Списки и словари являются персистентными и совместно используют хранилище между снимками: каждое изменение возвращает новое значение, тогда как существующие ссылки сохраняют своё прежнее содержимое.

`value.len()` и `len(value)` работают взаимозаменяемо для строк, списков, массивов, словарей, объектов и массивов данных, DataFrame и серий. Для поиска также используется синтаксис получателя, например `items.get(0)` и `data.keys()`.

## Длины списков в типах

`List<T, N>` описывает список ровно из `N` элементов. Если опустить `N` или указать `_`, длина остаётся неуказанной:

```ebi
let values = [1, 2, 3]                 # List<Number, 3>
let triple: List<Number, 3> = values
let arbitrary: List<Number> = values
let also_arbitrary: List<Number, _> = values
type Pair<T> = List<T, 2>
```

Средство проверки типов контролирует известные длины при присваиваниях, вызовах, возвратах и типизированном чтении. `map`, `scan`, `sort` и `reverse` сохраняют длину; `zip` берёт меньшую длину; `concat` складывает длины.

## Операции со списками

Методы списков возвращают новые неизменяемые списки и принимают именованные, обобщённые, ограниченные условием или анонимные обратные вызовы. Например, `[1, 2].append(3).len()` вычисляется в `3`.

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

| Метод | Поведение |
| --- | --- |
| `append(v)` / `appendleft(v)` / `pop()` / `popleft()` | Изменения в стиле двусторонней очереди на любом конце списка. |
| `get(index)` / `replace_at(index, value)` | Безопасное чтение (`Option`) или неизменяемая замена элемента. |
| `map(callback)` / `flat_map(callback)` | Преобразование каждого элемента; `flat_map` объединяет возвращённые списки. |
| `filter(callback)` | Сохранение элементов, для которых предикат возвращает `true`. |
| `reduce(callback)` | Свёртка начиная с первого элемента (завершается ошибкой на пустом списке). |
| `fold(initial, callback)` | Свёртка от явно заданного начального значения. |
| `scan(initial, callback)` | Возвращает аккумулятор после каждого элемента (сохраняет длину). |
| `any` / `all` / `find` / `position` | Предикаты с коротким замыканием (`find` и `position` возвращают `Option`). |
| `enumerate()` / `zip(other)` | Возвращают записи `{index, value}` или `{left, right}` (`zip` останавливается на более коротком списке). |
| `take(count)` / `drop(count)` / `slice(start=..., end=..., step=...)` | Выбор подсписков по тем же правилам, что и синтаксис срезов. |
| `reverse()` | Обратный порядок без изменения исходного списка. |
| `sort(key=..., reverse=false)` | Устойчивая сортировка; необязательная скалярная функция `key` вычисляется один раз для каждого элемента. |
| `unique(key=...)` | Сохранение первого вхождения каждого скалярного ключа в исходном порядке. |
| `bisect_left(value, lo=..., hi=...)` | Индекс вставки перед равными ключами во входных данных, отсортированных по возрастанию. |
| `bisect_right(value, lo=..., hi=...)` | Индекс вставки после равных ключей во входных данных, отсортированных по возрастанию. |

## Срезы и массивы

Используйте `items[start:end:step]` для получения среза списка или `Array<T>`. Конечная граница не включается, любую границу можно опустить, отрицательные границы отсчитываются с конца, а отрицательный шаг задаёт обход в обратном направлении. Шаг по умолчанию равен `1` (нулевой шаг является ошибкой).

```ebi
let items = [0, 1, 2, 3, 4]
let middle = items[1:4]      # [1, 2, 3]
let tail = items[-2:]        # [3, 4]
let every_other = items[::2] # [0, 2, 4]
let reversed = items[::-1]   # [4, 3, 2, 1]
```

Непрерывные срезы совместно используют хранилище коллекции. Для `Array<T>` срез выполняется вдоль первой оси и сохраняет остальные измерения.

## Dict, Counter, ChainMap и OrderedDict

- **`Dict`** использует строковые ключи. Используйте `with_key(key, value)` и `without_key(key)` для редактирования, `get(key)` для ключей, которые могут отсутствовать (`settings.get("theme").unwrap(Data("light"))`), и `decode<T>` для преобразования неструктурированного `Data` в типизированное значение:

```ebi-demo
let settings = {"presentation": {"title": "Daily readings"}}
decode<String>(settings["presentation"]["title"])
```

- **`Counter`** принимает список строк, строку (подсчёт посимвольно) или словарь знаковых счётчиков. `Counter.count` возвращает `0` для отсутствующих ключей; `Counter.update` и `Counter.subtract` возвращают новые словари; `Counter.total` учитывает отрицательные значения; `Counter.elements` повторяет ключи с положительными значениями; `Counter.most_common` возвращает записи `{key, count}` (при равенстве используется порядок ключей словаря):

```ebi-demo
let counts = Counter(["blue", "red", "blue", "green", "blue", "red"])
let updated = Counter.subtract(counts, ["red", "green"])
Counter.most_common(updated, 2)
```

- **`ChainMap`** выполняет поиск по списку словарей от первого к последнему (`ChainMap.get`, `ChainMap.flatten`). Используйте `appendleft`, чтобы добавить слой с более высоким приоритетом.
- **`OrderedDict`** сохраняет `keys` и `entries` в порядке вставки и предоставляет методы `OrderedDict.get`, `set`, `remove`, а также `move_to_end(last=false)` для перемещения ключа в начало.
