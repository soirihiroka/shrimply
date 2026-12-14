# المجموعات

القوائم والقواميس دائمة (persistent) وتشارك مساحة التخزين بين اللقطات: كل تعديل يُرجع قيمة جديدة بينما تحتفظ المراجع الحالية بمحتوياتها السابقة.

يعمل كل من `value.len()` و`len(value)` بالتبادل على السلاسل النصية، والقوائم، والمصفوفات، والقواميس، وكائنات/مصفوفات البيانات، وإطارات DataFrame، والسلاسل (series). تستخدم عمليات البحث أيضًا صيغة المُستقبِل، مثل `items.get(0)` و`data.keys()`.

## أطوال القوائم في الأنواع

يصف `List<T, N>` قائمةً تحتوي على `N` عنصرًا بالضبط. يؤدي حذف `N` أو كتابة `_` إلى ترك الطول غير محدد:

```ebi
let values = [1, 2, 3]                 # List<Number, 3>
let triple: List<Number, 3> = values
let arbitrary: List<Number> = values
let also_arbitrary: List<Number, _> = values
type Pair<T> = List<T, 2>
```

يفرض مدقق الأنواع الأطوال المعروفة عبر عمليات الإسناد، والاستدعاءات، والقيم المُرجَعة، والقراءات المُنمَّطة. تحافظ دوال `map` و`scan` و`sort` و`reverse` على الطول؛ بينما تأخذ `zip` الطول الأقصر؛ وتجمع `concat` الأطوال.

## عمليات القوائم

تُرجع توابع القوائم قوائمَ جديدةً غير قابلة للتغيير، وتقبل دوال رد نداء مُسمّاة، أو عامة، أو محروسة (guarded)، أو مجهولة. على سبيل المثال، يُقيَّم التعبير `[1, 2].append(3).len()` إلى `3`.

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

| التابع | السلوك |
| --- | --- |
| `append(v)` / `appendleft(v)` / `pop()` / `popleft()` | تعديلات بنمط رتل ثنائي الطرف (deque) عند أيّ من طرفي القائمة. |
| `get(index)` / `replace_at(index, value)` | قراءة آمنة (`Option`) أو استبدال عنصر بشكل غير قابل للتغيير. |
| `map(callback)` / `flat_map(callback)` | تحويل كل عنصر؛ وتقوم `flat_map` بضم القوائم المُرجَعة. |
| `filter(callback)` | الإبقاء على العناصر التي تُرجع دالة الشرط لها القيمة `true`. |
| `reduce(callback)` | الدمج بدءًا من العنصر الأول (يفشل على القائمة الفارغة). |
| `fold(initial, callback)` | الدمج بدءًا من قيمة ابتدائية صريحة. |
| `scan(initial, callback)` | إرجاع المُراكم بعد كل عنصر (يحافظ على الطول). |
| `any` / `all` / `find` / `position` | دوال شرط ذات دائرة قصر (`find` و`position` تُرجعان `Option`). |
| `enumerate()` / `zip(other)` | إرجاع سجلات `{index, value}` أو `{left, right}` (تتوقف `zip` عند القائمة الأقصر). |
| `take(count)` / `drop(count)` / `slice(start=..., end=..., step=...)` | تحديد قوائم فرعية باستخدام القواعد نفسها لصيغة التقطيع. |
| `reverse()` | عكس الترتيب دون تعديل المصدر. |
| `sort(key=..., reverse=false)` | فرز مستقر؛ تُقيَّم دالة `key` القياسية الاختيارية مرة واحدة لكل عنصر. |
| `unique(key=...)` | الإبقاء على أول ظهور لكل مفتاح قياسي بترتيب الإدخال. |
| `bisect_left(value, lo=..., hi=...)` | فهرس الإدراج قبل المفاتيح المتساوية في مُدخل مفروز تصاعديًا. |
| `bisect_right(value, lo=..., hi=...)` | فهرس الإدراج بعد المفاتيح المتساوية في مُدخل مفروز تصاعديًا. |

## التقطيع والمصفوفات

استخدم `items[start:end:step]` لتقطيع قائمة أو `Array<T>`. النهاية مستبعدة (غير شاملة)، ويمكن حذف أي حد، وتعدّ الحدود السالبة من النهاية، بينما تسير الخطوة السالبة إلى الخلف. الخطوة الافتراضية هي `1` (والخطوة الصفرية تُعد خطأً).

```ebi
let items = [0, 1, 2, 3, 4]
let middle = items[1:4]      # [1, 2, 3]
let tail = items[-2:]        # [3, 4]
let every_other = items[::2] # [0, 2, 4]
let reversed = items[::-1]   # [4, 3, 2, 1]
```

تتشارك الشرائح المتجاورة مساحة تخزين المجموعة. بالنسبة إلى `Array<T>`، يعمل التقطيع على طول المحور الأول ويحافظ على الأبعاد المتبقية.

## الأنواع Dict وCounter وChainMap وOrderedDict

- يستخدم **`Dict`** مفاتيح نصية. استخدم `with_key(key, value)` و`without_key(key)` لتعديله، و`get(key)` للمفاتيح التي قد تكون مفقودة (`settings.get("theme").unwrap(Data("light"))`)، و`decode<T>` لتحويل `Data` غير المهيكلة إلى قيمة مُنمَّطة:

```ebi-demo
let settings = {"presentation": {"title": "Daily readings"}}
decode<String>(settings["presentation"]["title"])
```

- يقبل **`Counter`** قائمةً من السلاسل النصية، أو سلسلةً نصية (تُعدّ حسب الحرف)، أو قاموسًا من التعدادات ذات الإشارة. تُرجع `Counter.count` القيمة `0` للمفاتيح المفقودة؛ وتُرجع `Counter.update` و`Counter.subtract` قواميس جديدة؛ ويشمل `Counter.total` التعدادات السالبة؛ وتكرر `Counter.elements` المفاتيح ذات التعدادات الموجبة؛ وتُرجع `Counter.most_common` سجلات `{key, count}` (مع فضّ التعادل بترتيب مفاتيح القاموس):

```ebi-demo
let counts = Counter(["blue", "red", "blue", "green", "blue", "red"])
let updated = Counter.subtract(counts, ["red", "green"])
Counter.most_common(updated, 2)
```

- يبحث **`ChainMap`** في قائمة من القواميس من الأول إلى الأخير (`ChainMap.get`، `ChainMap.flatten`). استخدم `appendleft` لإضافة طبقة ذات أولوية أعلى.
- يحتفظ **`OrderedDict`** بـ `keys` و`entries` مرتبةً حسب الإدراج، مع توابع `OrderedDict.get` و`set` و`remove`، و`move_to_end(last=false)` لنقل مفتاح إلى المقدمة.
