# الدوال

امنح الدالة معاملات مُنمَّطة ونوع إرجاع، ثم استدعها بالاسم أو باستخدام [صيغة وسوم XML](syntax.md#xml-tag-syntax).

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

تدعم الدوال المعمّمة (Generic) القيم الافتراضية لمعاملات النوع (`<T = Data>`) والقيود (`<T: Numeric>`). مرّر وسائط النوع بترتيب التصريح أو سمّها، كما في `choose<Right = String>(...)`. تسبق الوسائط الموضعية الوسائط المُسمّاة. ويمكن لوسيط النوع الذي تحذفه أن يُستنتج تلقائيًا أو يستخدم قيمته الافتراضية المُصرّح بها. كما تقبل أسماء الأنواع المعمّمة المستعارة الوسائط المُسمّاة أيضًا.

## الدوال النقية والإمكانات

تكون الدوال نقية (Pure) افتراضيًا: يمكنها قراءة وسائطها، وقيم `let` الخارجية غير القابلة للتعديل، والدوال المساعدة النقية، كما يمكنها تعديل المتغيرات المؤقتة المحلية. أما قراءة الحالة الخارجية أو كتابتها، أو استقبال إشارات حية، أو تنفيذ عمليات قراءة خارجية فيتطلب التصريح بإمكانات صريحة في تعريف الدالة:

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- تتيح `mut` المعاملات القابلة للتعديل وعمليات الكتابة الملحوظة.
- تتيح `sig` معاملات الإشارات الحية وإرجاع الإشارات.
- تتيح `ref` قراءة الحالة الخارجية القابلة للتعديل أو حالة الإشارات أو الموارد الخارجية.

تُعد الإمكانات جزءًا من نوع الدالة (مثل `fn (value: Number): Number` أو `fn<ref> (): Number`)، ويجب أن يسمح المُستدعي بكل إمكانية تتطلبها الدوال التي يستدعيها. تُعدّ `assert(condition, message=...)` المنطقية واستعلامات البيانات للقراءة فقط نقية.

## معاملات الإشارات والقيم المُرجعة

يأخذ المعامل العادي عيّنة من القيمة الحالية وقت الاستدعاء. ميّز المعامل ونوع الإرجاع بالكلمة `sig` (وامنح الدالة الإمكانية `<sig>`) لإبقاء القيم حية:

```ebi
fn<sig> twice(sig value: Number): sig Number {
    return value * 2
}

mut count = 1
sig doubled = twice(count)
let saved = doubled
count = 2
assert(doubled == 4)
assert(saved == 2)
```

يقبل معامل `sig` الثوابت أيضًا. اكتب `: sig List<Number>` لإرجاع قائمة حية.

## الدوال المجهولة

تستخدم الدوال المجهولة الصيغة نفسها للمعاملات المُنمَّطة ونوع الإرجاع، وتلتقط الارتباطات المعجمية (Lexical bindings):

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## التطبيق الجزئي

قدّم وسيطًا مُسمّى واحدًا أو أكثر لدالة ذات بند واحد مع ترك وسيط مطلوب واحد على الأقل مفتوحًا لإنشاء دالة جديدة للمعاملات المتبقية. يتحقق Ebi من أنواع الوسائط المربوطة فورًا. وبمجرد تقديم جميع الوسائط المطلوبة، يستدعي Ebi الدالة ويملأ أي معاملات اختيارية محذوفة بقيمها الافتراضية.

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

تُؤخذ عيّنة من الوسائط العادية المربوطة عند إنشاء الدالة الجزئية، بينما تبقى معاملات `sig` المربوطة حية. يمكن تمرير الدوال الجزئية كوسائط، أو إرجاعها، أو تخزينها في السجلات أو القوائم، أو تمريرها إلى [مظلّلات GPU](graphics/shaders.md).

## بنود الدوال المحروسة

يمكن للدالة التصريح بعدة بنود منفصلة تُختار عبر قيم نصية حرفية أو تقييدات عددية:

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

يمثل `Int` تقييدًا صحيحًا للنوع `Number`. تتطلب المقارنات وحدات متطابقة (مثل `Duration <= 1s`). يجب أن تكون نطاقات البنود منفصلة بما يمكن إثباته؛ فالبنود المتداخلة تُعد خطأً في التصريف بدلًا من حلّها وفق ترتيبها في المصدر.

## توثيق الدوال

ضع أسطر تعليقات متتالية تبدأ بـ `#` أو `##` مباشرة فوق التصريح بالدالة لتوثيقها. يعرض خادم اللغة ملخص Markdown عند التمرير، والإكمال التلقائي، ومساعدة التوقيع. استخدم `@param` للمعاملات، و`@returns` للنتيجة، و`@example` للأمثلة:

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

اكتب تعليقات توثيقية منفصلة فوق بنود التحميل الزائد لوصف كل بند.
