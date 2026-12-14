# संग्रह

लिस्ट और डिक्शनरी स्थायी (persistent) होती हैं और स्नैपशॉट के बीच स्टोरेज साझा करती
हैं: हर संपादन एक नया मान लौटाता है जबकि मौजूदा संदर्भ अपनी पिछली सामग्री बनाए रखते
हैं।

`value.len()` और `len(value)` स्ट्रिंग, लिस्ट, ऐरे, डिक्शनरी, डेटा ऑब्जेक्ट/ऐरे,
DataFrame और सीरीज़ पर परस्पर विनिमेय रूप से काम करते हैं। लुकअप भी रिसीवर सिंटैक्स
का उपयोग करते हैं, जैसे `items.get(0)` और `data.keys()`।

## प्रकारों में लिस्ट की लंबाई

`List<T, N>` ठीक `N` तत्वों वाली लिस्ट का वर्णन करता है। `N` को छोड़ने या `_`
लिखने पर लंबाई अनिर्दिष्ट रहती है:

```ebi
let values = [1, 2, 3]                 # List<Number, 3>
let triple: List<Number, 3> = values
let arbitrary: List<Number> = values
let also_arbitrary: List<Number, _> = values
type Pair<T> = List<T, 2>
```

टाइप चेकर असाइनमेंट, कॉल, रिटर्न और टाइप किए गए रीड में ज्ञात लंबाइयों को लागू करता
है। `map`, `scan`, `sort` और `reverse` लंबाई को सुरक्षित रखते हैं; `zip` छोटी लंबाई
लेता है; `concat` लंबाइयों को जोड़ता है।

## लिस्ट संचालन

लिस्ट विधियाँ नई अपरिवर्तनीय (immutable) लिस्ट लौटाती हैं और नामित, जेनेरिक, गार्डेड
या अनाम कॉलबैक स्वीकार करती हैं। उदाहरण के लिए, `[1, 2].append(3).len()` का मान
`3` होता है।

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

| विधि | व्यवहार |
| --- | --- |
| `append(v)` / `appendleft(v)` / `pop()` / `popleft()` | लिस्ट के किसी भी सिरे पर Deque-शैली के संपादन। |
| `get(index)` / `replace_at(index, value)` | सुरक्षित रीड (`Option`) या अपरिवर्तनीय तत्व प्रतिस्थापन। |
| `map(callback)` / `flat_map(callback)` | प्रत्येक आइटम को रूपांतरित करें; `flat_map` लौटाई गई लिस्ट को जोड़ता है। |
| `filter(callback)` | उन आइटमों को रखें जिनके लिए प्रेडिकेट `true` लौटाता है। |
| `reduce(callback)` | पहले आइटम से संयोजन शुरू करें (खाली लिस्ट पर विफल होता है)। |
| `fold(initial, callback)` | स्पष्ट प्रारंभिक मान से संयोजन करें। |
| `scan(initial, callback)` | प्रत्येक आइटम के बाद संचायक (accumulator) लौटाएँ (लंबाई सुरक्षित रहती है)। |
| `any` / `all` / `find` / `position` | शॉर्ट-सर्किटिंग प्रेडिकेट (`find` और `position` `Option` लौटाते हैं)। |
| `enumerate()` / `zip(other)` | `{index, value}` या `{left, right}` रिकॉर्ड लौटाएँ (`zip` छोटी लिस्ट पर रुकता है)। |
| `take(count)` / `drop(count)` / `slice(start=..., end=..., step=...)` | स्लाइस सिंटैक्स के समान नियमों का उपयोग करके उप-लिस्ट चुनें। |
| `reverse()` | स्रोत को बदले बिना क्रम उलटें। |
| `sort(key=..., reverse=false)` | स्थिर सॉर्ट; वैकल्पिक स्केलर `key` फ़ंक्शन प्रति आइटम एक बार मूल्यांकित होता है। |
| `unique(key=...)` | इनपुट क्रम में प्रत्येक स्केलर कुंजी की पहली उपस्थिति रखें। |
| `bisect_left(value, lo=..., hi=...)` | आरोही क्रम में सॉर्ट किए गए इनपुट में समान कुंजियों से पहले का सम्मिलन इंडेक्स। |
| `bisect_right(value, lo=..., hi=...)` | आरोही क्रम में सॉर्ट किए गए इनपुट में समान कुंजियों के बाद का सम्मिलन इंडेक्स। |

## स्लाइसिंग और ऐरे

लिस्ट या `Array<T>` को स्लाइस करने के लिए `items[start:end:step]` का उपयोग करें।
अंतिम सीमा अपवर्जित (exclusive) होती है, कोई भी सीमा छोड़ी जा सकती है, ऋणात्मक
सीमाएँ अंत से गिनी जाती हैं, और ऋणात्मक स्टेप पीछे की ओर चलता है। डिफ़ॉल्ट स्टेप
`1` है (शून्य स्टेप एक त्रुटि है)।

```ebi
let items = [0, 1, 2, 3, 4]
let middle = items[1:4]      # [1, 2, 3]
let tail = items[-2:]        # [3, 4]
let every_other = items[::2] # [0, 2, 4]
let reversed = items[::-1]   # [4, 3, 2, 1]
```

सतत (contiguous) स्लाइस संग्रह स्टोरेज साझा करते हैं। `Array<T>` के लिए, स्लाइसिंग
पहले अक्ष के साथ काम करती है और शेष आयामों को सुरक्षित रखती है।

## Dict, Counter, ChainMap और OrderedDict

- **`Dict`** स्ट्रिंग कुंजियों का उपयोग करता है। इसे संपादित करने के लिए
  `with_key(key, value)` और `without_key(key)`, अनुपस्थित हो सकने वाली कुंजियों के
  लिए `get(key)` (`settings.get("theme").unwrap(Data("light"))`), और असंरचित
  `Data` को टाइप किए गए मान में रूपांतरित करने के लिए `decode<T>` का उपयोग करें:

```ebi-demo
let settings = {"presentation": {"title": "Daily readings"}}
decode<String>(settings["presentation"]["title"])
```

- **`Counter`** स्ट्रिंग की लिस्ट, एक स्ट्रिंग (वर्ण के अनुसार गिनी गई), या चिह्नित
  गिनती वाली डिक्शनरी स्वीकार करता है। `Counter.count` अनुपस्थित कुंजियों के लिए `0`
  लौटाता है; `Counter.update` और `Counter.subtract` नई डिक्शनरी लौटाते हैं;
  `Counter.total` में ऋणात्मक गिनती भी शामिल होती है; `Counter.elements` धनात्मक
  गिनती वाली कुंजियों को दोहराता है; `Counter.most_common` `{key, count}` रिकॉर्ड
  लौटाता है (बराबरी की स्थिति में डिक्शनरी कुंजी क्रम का उपयोग करता है):

```ebi-demo
let counts = Counter(["blue", "red", "blue", "green", "blue", "red"])
let updated = Counter.subtract(counts, ["red", "green"])
Counter.most_common(updated, 2)
```

- **`ChainMap`** डिक्शनरियों की एक लिस्ट में पहले से अंतिम तक खोज करता है
  (`ChainMap.get`, `ChainMap.flatten`)। उच्च-प्राथमिकता वाली परत जोड़ने के लिए
  `appendleft` का उपयोग करें।
- **`OrderedDict`** सम्मिलन-क्रम में `keys` और `entries` को बनाए रखता है, जिसमें
  `OrderedDict.get`, `set`, `remove` और किसी कुंजी को आगे लाने के लिए
  `move_to_end(last=false)` शामिल हैं।
