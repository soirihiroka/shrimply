# Переход с After Effects

В выражениях After Effects используется JavaScript или ExtendScript. В выражениях Shrimply
используется [Ebi](syntax.md). Приведённые ниже примеры показывают, как перенести распространённые приёмы.

`value` — это значение свойства до применения выражения. `t` — точное время клипа.
Когда выражению требуется обычное число, Ebi использует его значение в секундах. См.
[Выражения свойств](expressions.md), чтобы узнать о доступных входных данных и функциях.

## Непрерывное движение

Этот пример вращает объект на 40 градусов в секунду:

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

## Переменные

- `let` фиксирует значение в момент выполнения привязки. Используйте его для значений, которые нужно сохранить.
- `mut` создаёт переменную, которую можно переназначить.
- `sig` создаёт реактивную формулу в сцене Ebi. Когда значение, от которого она зависит,
  меняется, сигнал использует новое значение. Выражения свойств и так вычисляются
  для каждого отсчёта, поэтому используйте в них `let` и `mut`. См.
  [Привязки и реактивность](variables.md#bindings-and-reactivity).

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

## Wiggle и shake

`wiggle(frequency, amount)` колеблется вокруг текущего значения. Умножьте
время в секундах на частоту. Умножьте результат `shake` на
амплитуду и прибавьте к текущему значению.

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

Для 2D-свойства задайте каждой оси собственный seed:

```ebi
[
  x + shake(t * 5, 0) * 20,
  y + shake(t * 5, 1) * 20
]
```

## Осцилляция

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

## Переназначение значений

`lerp` с ограниченным значением прогресса заменяет `linear`. Этот пример выполняет переход от
0 до 100 за две секунды:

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

## Условия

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

## Чего нет в Shrimply

Здесь нет `thisComp`, `thisLayer` и ссылок на другие свойства.
Выражения не могут считывать ключевые кадры, поэтому `loopIn()`, `loopOut()` и
`valueAtTime()` вызывать негде.

Чтобы зациклить клип, поддерживающий стратегию повтора, откройте **Параметры → Повтор** в инспекторе
и установите **Стратегия** в значение **Повтор** или **Пинг-понг**.
