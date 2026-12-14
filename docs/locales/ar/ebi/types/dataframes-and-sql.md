# إطارات DataFrame وSQL

يتيح لك Ebi تحويل قوائم السجلات المُنمَّطة إما باستخدام عمليات أعمدة `DataFrame` أو استعلامات SQL المضمنة عبر `query<T>`. ويُنتج كلاهما بيانات مُنمَّطة جاهزة لـ [المخططات](../elements/charts.md).

## إطارات DataFrame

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

غيّر **الحد الأدنى للإطارات** لضبط حد القطع. استدعِ `.to_list()` عندما تحتاج إلى استعادة الصفوف أو أحد الأعمدة كـ `List` مُنمَّطة.

### عمليات الصفوف والأعمدة

| العملية | الغرض |
| --- | --- |
| `df["value"]` | استخراج عمود مُنمَّط (`Series`). |
| `df.select(["x", "y"])` | الإبقاء على أعمدة محددة. |
| `df[df["value"] > 0]` | تصفية الصفوف باستخدام قناع منطقي مبني من `df`. |
| `df.assign(ratio=df["x"] / df["y"])` | إضافة عمود أو استبداله. |
| `df.sort_values("value", ascending=false)` | فرز الصفوف. |
| `df.head(5)`, `df.tail(5)` | أخذ الصفوف الأولى أو الأخيرة. |
| `df.groupby("category").agg({value="sum"})` | تجميع الصفوف لكل فئة. |
| `df.merge(other, on="id", how="left")` | ضمّ إطاري بيانات بناءً على عمود مفتاح. |
| `df["value"].mean()`, `.sum()`, `.count()`, `.min()`, `.max()` | تلخيص عمود. |
| `df["value"].isna()`, `.fillna(0)` | اكتشاف القيم المفقودة أو استبدالها. |
| `df.dropna(subset=["value"])` | حذف الصفوف التي تحتوي على قيم مفقودة في الأعمدة المحددة. |

تُرجع كل عملية إطار `DataFrame` جديدًا غير قابل للتغيير. يجب أن تكون أسماء الأعمدة قيمًا حرفية (literals)، ويجب أن تأتي الأقنعة المنطقية من الإطار الذي تجري تصفيته.

## استعلامات SQL

استخدم `query<T>` لتنفيذ استعلام SQL على قائمة مُنمَّطة واحدة أو أكثر من السجلات واستعادة `List<T>` مُتحقَّق منها:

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

غيّر **الحد الأدنى للكلمات** لتصفية صفوف النتيجة. استخدم `{value}` داخل سلسلة SQL النصية لربط المعاملات بأمان، أو `SqlIdent(name)` لاقتباس معرّف ديناميكي. تتحقق `query<Caption>` من تطابق الأعمدة المُرجَعة مع `Caption`. استخدم `Option<T>` للأعمدة التي تقبل القيم الفارغة (nullable) و`ORDER BY` متى كان ترتيب الصفوف مهمًا.
