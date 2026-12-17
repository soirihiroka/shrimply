# المنحنيات

```ebi-demo-open
let route = Curve(keys=[
    Keyframe(time=0s, value=-138pt, interpolation="linear"),
    Keyframe(time=1s, value=0pt),
    Keyframe(time=2s, value=138pt),
    Keyframe(time=3s, value=-138pt)
])
mut position_x = -138pt
let track = <Box w-300 h-4 rounded-full bg-dark3 x_align={Align.Center} y_align={Align.Center}/>
let marker = <Box w-34 h-34 rounded-full fill="green3" position={[position_x,0pt]} x_align={Align.Center} y_align={Align.Center}/>
track
marker
animate(position_x, curve=route)
```


## القيم ذات الإطارات المفتاحية

يربط `Curve<T>` الزمن بقيمة رقمية قياسية أو قائمة رقمية ثابتة الحجم.

```ebi-signature
curve.sample(time: Duration): T
curve.at(progress: Number): T
curve.duration(): Duration
```

تستخدم `sample` طابعًا زمنيًا دقيقًا؛ بينما تستخدم `at` التقدم المُطبَّع 0..1. تحتفظ القيم خارج فترة المفاتيح بأقرب نقطة طرفية. وتفشل الأزمنة السالبة.

تأخذ `animate` إما `to=` مع مدة زمنية أو `curve=`. مع المنحنى، تكون المدة الافتراضية هي آخر طابع زمني له؛ وتُعيد المدة الصريحة ضبط توقيته. لا يمكن الجمع بين `ease` و`curve`.

## معاملات الإطار المفتاحي

تُرجع `Keyframe(time: Duration, value: T, ...)` سجلًا يُستخدم في `Curve(keys=[...])`. يجب أن تكون لجميع المفاتيح وحدات وأطوال قوائم متطابقة.

| المعامل | النوع / الافتراضي | المعنى |
| --- | --- | --- |
| `time` | `Duration`؛ مطلوب | الطابع الزمني؛ المفتاح الأول صفر، والأزمنة اللاحقة تتزايد تزايدًا صارمًا. |
| `value` | قيمة رقمية قياسية أو قائمة رقمية ثابتة الحجم؛ مطلوب | القيمة عند المفتاح. |
| `interpolation` | `"bezier"` (افتراضي)، `"linear"`، `"hold"` | كيفية اتصال هذا المفتاح بالمفتاح التالي. |
| `tangents` | `"auto_clamped"` (افتراضي)، `"auto"`، `"manual"` | مقابض تلقائية مع/بدون تقييد التجاوز، أو مقابض يدوية. |
| `handle_in` / `handle_out` | `{time: Duration, value: T}` اختياري | إزاحات من هذا المفتاح؛ زمن الدخول غير موجب، وزمن الخروج غير سالب. |

اعكس `List` المفاتيح لتعديل الإطارات المفتاحية في Shrimply. يجب أن تظل مقابض المماسات مرتبة داخل كل مقطع.

## المسارات الهندسية

يعرّف `Curve(points=[[0,0], [10,20], [30,20]])` مسارًا دون ساعة زمنية. تأخذ `at(progress)` عينةً للمسافة على طوله؛ وتُرجع `direction(progress)` مماسّه. حرّك قيمة تقدم قياسية للتحكم في سرعة الانتقال. تتطلب كل من `sample` الموقّتة و`duration` و`animate(curve=...)` إطارات مفتاحية.

مرّر مسارًا ثنائي الأبعاد كهدف لـ `move_to`. تحدد نقطتاه الأولى والأخيرة موضعي بداية العنصر ونهايته. استخدم إحداثيَي `pt` أو نسبتين مئويتين عند كل نقطة، مع توحيد الوحدات في المسار بأكمله.

```ebi
let arc = Curve(points=[[-120pt, 80pt], [0pt, -75pt], [120pt, 80pt]])
marker.move_to(arc, duration=800ms)
```

تستخدم المسارات الهندسية التوقيت الخطي افتراضيًا وتقبل `ease=`. أما المسارات ذات الإطارات المفتاحية فتستخدم طوابعها الزمنية ومقابض التسهيل (easing) الخاصة بها. اضبط `duration=` لإعادة ضبط توقيتها.
