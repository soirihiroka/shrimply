# מעבר מ־After Effects

ביטויים ב־After Effects משתמשים ב־JavaScript או ב־ExtendScript. ביטויים
ב־Shrimply משתמשים ב־[Ebi](syntax.md). הדוגמאות למטה מתרגמות תבניות נפוצות.

`value` הוא ערך המאפיין לפני הביטוי. `t` הוא זמן הקליפ המדויק. כאשר ביטוי
זקוק למספר רגיל, Ebi משתמש בערכו בשניות. ראו
[ביטויי מאפיינים](expressions.md) עבור הקלטים והפונקציות הזמינים.

## תנועה רציפה

קוד זה מסתובב ב־40 מעלות לשנייה:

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

## משתנים

- `let` לוכד תמונת מצב כשהקישור רץ. השתמשו בו עבור ערכים שתרצו לשמור.
- `mut` יוצר משתנה שאפשר להציב לו ערך מחדש.
- `sig` יוצר נוסחה חיה בסצנת Ebi. כשערך שהיא תלויה בו משתנה, האות משתמש בערך
  החדש. ביטויי מאפיינים כבר רצים בכל דגימה, לכן השתמשו ב־`let` וב־`mut`
  בביטויים אלה. ראו [קישורים ותגובתיות](variables.md#bindings-and-reactivity).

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

## רטט וטלטול

`wiggle(frequency, amount)` משתנה סביב הערך הנוכחי. הכפילו את הזמן בשניות
בתדירות. כפלו את התוצאה של `shake` בעוצמה והוסיפו אותה לערך הנוכחי.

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

עבור מאפיין דו־ממדי, תנו לכל ציר זרע משלו:

```ebi
[
  x + shake(t * 5, 0) * 20,
  y + shake(t * 5, 1) * 20
]
```

## תנודה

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

## מיפוי מחדש של ערכים

`lerp` עם ערך התקדמות חסום מחליפה את `linear`. קוד זה נע מ־0 ל־100 במשך
שתי שניות:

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

## תנאים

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

## מה שאין ב־Shrimply

אין `thisComp`, `thisLayer` או קישור למאפיין אחר. ביטויים אינם יכולים לקרוא
פריימי מפתח, כך של־`loopIn()`, `loopOut()` ו־`valueAtTime()` אין על מה לפעול.

כדי להריץ בלולאה קליפ התומך באסטרטגיית חזרה, פתחו את **אפשרויות ← חזרה**
במפקח והגדירו את **אסטרטגיה** ל־**חזרה** או **פינג־פונג**.
