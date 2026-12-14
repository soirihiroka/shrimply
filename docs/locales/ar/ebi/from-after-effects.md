# من After Effects

تستخدم تعبيرات After Effects لغة JavaScript أو ExtendScript. أما تعبيرات Shrimply
فتستخدم [Ebi](syntax.md). تترجم الأمثلة أدناه الأنماط الشائعة.

`value` هي الخاصية قبل التعبير. `t` هو وقت المقطع الدقيق.
عندما يحتاج التعبير إلى رقم عادي، يستخدم Ebi قيمته بالثواني. راجع
[تعبيرات الخصائص](expressions.md) للاطلاع على المدخلات والدوال المتاحة.

## الحركة المستمرة

يدور هذا بمقدار 40 درجة في الثانية:

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
time * 40
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
t * 40
```

</figure>

</div>

## المتغيرات

- يأخذ `let` لقطة عند تشغيل الربط. استخدمه للقيم التي تريد الاحتفاظ بها.
- ينشئ `mut` متغيرًا يمكنك إعادة تعيينه.
- ينشئ `sig` صيغة حية في مشهد Ebi. عندما تتغير قيمة يعتمد عليها،
  تستخدم الإشارة القيمة الجديدة. تعمل تعبيرات الخصائص بالفعل
  عند كل عينة، لذا استخدم `let` و `mut` في تلك التعبيرات. راجع
  [الروابط والتفاعلية](variables.md#bindings-and-reactivity).

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
speed = 40;
speed = 20;
time * speed
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
let initial_speed = 40
mut speed = initial_speed
speed = 20
t * speed
```

</figure>

</div>

## التمايل والاهتزاز

يتغير `wiggle(frequency, amount)` حول القيمة الحالية. اضرب
الوقت بالثواني في التردد. اضرب نتيجة `shake` في
المقدار وأضفها إلى القيمة الحالية.

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
wiggle(5, 20)
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
value + shake(t * 5) * 20
```

</figure>

</div>

لخاصية ثنائية الأبعاد، امنح كل محور بذرته الخاصة:

```ebi
[
  x + shake(t * 5, 0) * 20,
  y + shake(t * 5, 1) * 20
]
```

## التذبذب

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
value + Math.sin(time * 4) * 20
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
value + sin(t * 4) * 20
```

</figure>

</div>

## إعادة تعيين القيم

يحل `lerp` مع قيمة تقدم محصورة (clamped) محل `linear`. ينتقل هذا من
0 إلى 100 خلال ثانيتين:

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
linear(time, 0, 2, 0, 100)
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
lerp(0, 100, clamp(t / 2s, 0, 1))
```

</figure>

</div>

## الشروط

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
time < 1 ? 0 : 100
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
t < 1 ? 0 : 100
```

</figure>

</div>

## ما لا يتوفر في Shrimply

لا يوجد `thisComp` أو `thisLayer` أو ربط بخاصية أخرى.
لا يمكن للتعبيرات قراءة الإطارات المفتاحية، لذا لا تملك `loopIn()` و `loopOut()` و
`valueAtTime()` ما تستدعيه.

لتكرار مقطع يدعم استراتيجية التكرار، افتح **الخيارات → التكرار** في الفاحص
واضبط **الاستراتيجية** على **تكرار** أو **ارتداد (Ping Pong)**.
