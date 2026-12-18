# Ebi Presenter

في معاينة Ebi على الويب، اختر **Present** لبدء عرض محدود المدة. استخدم **Fullscreen** لملء الشاشة و**Done** للعودة إلى المخطط الزمني.

* يبدأ التشغيل عند الفتح ويتوقف مؤقتًا عند أول نقطة توقف `page()`.
* يتقدّم الضغط على <kbd>Right</kbd> أو <kbd>Page Down</kbd> أو <kbd>Space</kbd> إلى نقطة التوقف التالية.
* يرجع الضغط على <kbd>Left</kbd> أو <kbd>Page Up</kbd> إلى نقطة التوقف السابقة (أو يعود إلى آخر نقطة توقف تم بلوغها أثناء الانتقال).
* يبدّل <kbd>F11</kbd> وضع ملء الشاشة؛ ويخرج <kbd>Escape</kbd> من وضع ملء الشاشة.

ضع `page()` في تسلسل التحريك الخارجي أينما ينبغي للتشغيل أن يتوقف مؤقتًا. يتوقف العارض أيضًا في نهاية أي حركة بعد آخر `page()`. ويعامل التصيير العادي في Ebi الدالة `page()` على أنها ذات مدة صفرية. استخدم `wait(duration)` للتوقفات المؤقتة ذات المدة الزمنية المحددة. تبقى الطبقات مستمرة عبر الصفحات، لذا أخفِ العناصر السابقة أو حرّكها للخارج عند الانتقال للأمام.

```ebi-demo-open
let first = <Text font_size={64pt}>First page</Text>
first
page()
first.shift([-120%, 0%], duration=0s)
let second = <Text font_size={64pt}>Second page</Text>
second
page()
second.shift([-120%, 0%], duration=300ms)
let third = <Text font_size={64pt}>Third page</Text>
third
page()
```
