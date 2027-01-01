# Manim

يمكن لـ Shrimply وضع مشهد [3b1b Manim](https://github.com/3b1b/manim) على الخط الزمني. يُصيَّر المشهد بأبعاد لوحة المشروع ومعدل الإطارات الخاص به، مع خلفية شفافة.

تحتاج ملفات Manim إلى موافقة قبل تشغيلها. راجع [موثوقية المصادر](../integrations.md#source-trust).

تعمل مشاهد Manim في مشاريع سطح المكتب المحلية فقط، وليست متوافقة مع مشاريع [Project Server](../../servers/project-server.md) المشتركة أو [محرر الويب](../web.md). نظراً لأن Manim ينفذ Python مباشرة على ملفات محلية وقد يستورد وحدات شقيقة أو أصولاً خارجية، صيّر مشاهد Manim إلى ملفات وسائط قبل إضافتها إلى مشروع مشترك.

## إنشاء مشهد

يستخدم Shrimply إصدارًا مثبتًا من ManimGL. على نظام Windows وحزمة Flatpak، في المرة الأولى التي تفتح فيها مشهد Manim، ينزّل Shrimply بيئة Manim ويخزنها مؤقتًا للاستخدام دون اتصال بالإنترنت. يستخدم نظام Windows أداة `uv` من متغير البيئة `UV` أو من `PATH` عند توفرها. وإلا، ينزّل Shrimply ملف `uv.exe` ويتحقق منه ويحتفظ به في `%LOCALAPPDATA%\Shrimply\uv`.

تستورد ملفات المشاهد وحدة `manimlib` وتعرّف فئة فرعية واحدة على الأقل من `Scene`.

```python
from manimlib import *


class HelloShrimply(Scene):
    def construct(self):
        square = Square()
        circle = Circle()
        circle.set_fill(BLUE, opacity=0.5)

        self.play(ShowCreation(square))
        self.wait()
        self.play(ReplacementTransform(square, circle))
        self.wait()
```

تحدد استدعاءات `play` و`wait` في المشهد مدته الزمنية. يحدّث Shrimply عنصر الخط الزمني بتلك المدة بعد تحميل المشهد. يصبح المشهد الذي لا يحتوي على أي استدعاء لـ `play` أو `wait` إطارًا ثابتًا واحدًا.

## استيراد مشهد وتحريره

استورد ملف `.py` إلى مسار فيديو باستخدام **استيراد وسائط…**، أو اسحبه إلى الخط الزمني. حدد العنصر لفتح عناصر تحكم Manim الخاصة به في الفاحص.

إذا كان الملف يعرّف عدة فئات مشاهد، فاختر واحدة منها عبر عنصر التحكم **المشهد**. يؤدي تغيير المشهد إلى مسح قيم المعاملات من المشهد المحدد سابقًا. يعمل خيار **تنعيم الحواف** على تنعيم الحواف ويستغرق وقتًا أطول.

بعد تحرير مصدر Python، انقر على زر إعادة التحميل في فاحص Manim لإعادة بناء المشهد وتحديث قائمة المشاهد والمعاملات الخاصة به. تظهر أخطاء Python في الفاحص نفسه.

## إظهار المعاملات في الفاحص

تحوّل `shrimply_manim` قيم Python إلى عناصر تحكم في الفاحص. يُرجع كل استدعاء القيمة المضبوطة في Shrimply، أو القيمة الافتراضية إذا لم تُضبط بعد. يوفّر Shrimply وحدة `shrimply_manim` أثناء تحميل المشهد، وهي ليست جزءًا من Manim الأساسي.

استدعِ الدوال داخل `construct` حتى يُظهر كل مشهد عناصر التحكم الخاصة به فقط:

```python
from fractions import Fraction

from manimlib import *
from shrimply_manim import use_color, use_fraction, use_float, use_option


class ReflectedScene(Scene):
    def construct(self):
        radius = use_float(
            1.0,
            min=0.25,
            max=3.0,
            step=0.25,
            key="radius",
            label="Radius",
        )
        color = use_color("blue3", key="color", label="Color")
        entrance = use_option(
            ["Draw", "Fade"],
            key="entrance",
            label="Entrance",
        )
        hold = use_fraction(
            Fraction(1, 2),
            key="hold",
            label="Hold time",
        )

        circle = Circle(radius=radius)
        circle.set_fill(color, opacity=0.5)
        if entrance == "Draw":
            self.play(ShowCreation(circle))
        else:
            self.play(FadeIn(circle))
        self.wait(hold)
```

### عناصر التحكم المتاحة

| الدالة | عنصر التحكم في الفاحص | خيارات مفيدة |
| --- | --- | --- |
| `use_int(default=0)` | حقل عدد صحيح | `min` و`max` و`step` الموجب |
| `use_float(default=0.0)` | حقل عدد عشري | `min` و`max` و`step` الموجب |
| `use_fraction(default=Fraction(0))` | حقل عدد عشري دقيق | يُستخدم للمدد الزمنية والقيم الأخرى التي ينبغي أن تبقى دقيقة |
| `use_color(default="blue3")` | منتقي اللون | قيمة `#RRGGBB` أو لون Adwaita من `blue1` إلى `blue5`، وبالمثل للألوان green وyellow وorange وred وpurple وbrown وlight وdark |
| `use_option(options, default=None)` | قائمة اختيارات | تسلسل غير فارغ من السلاسل النصية الفريدة؛ يكون العنصر الأول هو الافتراضي عند حذف `default` |
| `use_bool(default=False)` | مفتاح تبديل | `True` أو `False` |
| `use_string(default="")` | حقل نصي من سطر واحد | أي سلسلة نصية |

تقبل كل دالة أيضًا الوسيطين المسميين فقط `key` و`label`. `label` هو الاسم الظاهر في الفاحص، و`key` هو المعرّف الثابت المستخدم لحفظ القيمة في المشروع.

### إرشادات المعاملات

* امنح كل معامل مفتاح `key` صريحًا وفريدًا. يتبع المفتاح المُولَّد ترتيب الاستدعاء، لذا فإن إضافة معامل أو نقله قد يربط قيمة محفوظة بعنصر تحكم خاطئ.
* حافظ على الاستدعاءات غير مشروطة وبترتيب ثابت، حتى يظل الفاحص مستقرًا عند تغيّر معامل آخر.
* تعامل مع نوع المفتاح على أنه ثابت. إذا تغيّر النوع، فاختر مفتاحًا جديدًا أو أعد ضبط المعامل في الفاحص.
* يظهر أي معامل على مستوى نطاق الوحدة، بما في ذلك المعاملات الموجودة في وحدة شقيقة يستوردها المشهد، في كل مشهد داخل الملف. تنتمي القيم الخاصة بالمشهد إلى داخل `construct`.
