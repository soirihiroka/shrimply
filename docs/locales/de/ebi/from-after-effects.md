# Von After Effects wechseln

After Effects-Ausdrücke verwenden JavaScript oder ExtendScript.
Shrimply-Ausdrücke nutzen [Ebi](syntax.md). Die folgenden Beispiele übersetzen
häufige Muster.

`value` ist die Eigenschaft vor dem Ausdruck. `t` ist die exakte Clip-Zeit.
Wenn ein Ausdruck eine einfache Zahl benötigt, verwendet Ebi deren Wert in
Sekunden. Unter [Eigenschafts-Ausdrücke](expressions.md) findest du die
verfügbaren Eingaben und Funktionen.

## Kontinuierliche Bewegung

Dies dreht um 40 Grad pro Sekunde:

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

## Variablen

- `let` erstellt einen Schnappschuss, wenn die Bindung ausgeführt wird. Verwende
  es für Werte, die du behalten möchtest.
- `mut` erstellt eine Variable, die du neu zuweisen kannst.
- `sig` erstellt eine Live-Formel in einer Ebi-Szene. Wenn sich ein Wert ändert,
  von dem es abhängt, verwendet das Signal den neuen Wert.
  Eigenschafts-Ausdrücke laufen bereits bei jedem Abtastwert, verwende in
  ihnen also `let` und `mut`. Siehe
  [Bindungen und Reaktivität](variables.md#bindings-and-reactivity).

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

## Wiggle und Shake

`wiggle(frequency, amount)` schwankt um den aktuellen Wert. Multipliziere die
Zeit in Sekunden mit der Frequenz. Skaliere das Ergebnis von `shake` mit dem
Betrag und addiere es zum aktuellen Wert.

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

Gib bei einer 2D-Eigenschaft jeder Achse ihren eigenen Seed:

```ebi
[
  x + shake(t * 5, 0) * 20,
  y + shake(t * 5, 1) * 20
]
```

## Oszillation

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

## Werte neu abbilden

`lerp` mit einem begrenzten Fortschrittswert ersetzt `linear`. Dies bewegt sich
über zwei Sekunden von 0 auf 100:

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

## Bedingungen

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

## Was es in Shrimply nicht gibt

Es gibt kein `thisComp`, kein `thisLayer` und keine Verknüpfung zu einer
anderen Eigenschaft. Ausdrücke können keine Keyframes lesen, daher haben
`loopIn()`, `loopOut()` und `valueAtTime()` nichts zum Aufrufen.

Um einen Clip in einer Schleife abzuspielen, der eine Wiederholungsstrategie
unterstützt, öffne **Optionen → Wiederholen** im Inspektor und setze
**Strategie** auf **Wiederholen** oder **Ping-Pong**.
