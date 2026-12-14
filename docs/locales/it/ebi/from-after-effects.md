# Da After Effects

Le espressioni di After Effects usano JavaScript o ExtendScript. Le espressioni di Shrimply
usano [Ebi](syntax.md). Gli esempi seguenti traducono i pattern più comuni.

`value` è la proprietà prima dell'espressione. `t` è il tempo esatto della clip.
Quando un'espressione richiede un numero semplice, Ebi usa il suo valore in secondi. Consulta
[Espressioni delle proprietà](expressions.md) per gli input e le funzioni disponibili.

## Movimento continuo

Questo ruota di 40 gradi al secondo:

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

## Variabili

- `let` cattura un'istantanea quando il binding viene eseguito. Usalo per i valori che vuoi mantenere.
- `mut` crea una variabile che puoi riassegnare.
- `sig` crea una formula reattiva in una scena Ebi. Quando un valore da cui dipende
  cambia, il segnale usa il nuovo valore. Le espressioni delle proprietà vengono già eseguite
  a ogni campione, quindi usa `let` e `mut` al loro interno. Consulta
  [Binding e reattività](variables.md#bindings-and-reactivity).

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

## Wiggle e shake

`wiggle(frequency, amount)` varia attorno al valore corrente. Moltiplica
il tempo in secondi per la frequenza. Scala il risultato di `shake` in base
all'ampiezza (`amount`) e sommalo al valore corrente.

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

Per una proprietà 2D, assegna a ciascun asse il proprio seed:

```ebi
[
  x + shake(t * 5, 0) * 20,
  y + shake(t * 5, 1) * 20
]
```

## Oscillazione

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

## Rimappatura dei valori

`lerp` con un valore di avanzamento limitato sostituisce `linear`. Questo sposta il valore da
0 a 100 nell'arco di due secondi:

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

## Condizioni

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

## Cosa non è presente in Shrimply

Non esistono `thisComp`, `thisLayer` né collegamenti a un'altra proprietà.
Le espressioni non possono leggere i fotogrammi chiave, quindi `loopIn()`, `loopOut()` e
`valueAtTime()` non hanno nulla da richiamare.

Per mandare in ciclo una clip che supporta una strategia di ripetizione, apri **Opzioni → Ripeti** nell'ispettore
e imposta **Strategia** su **Ripeti** o **Ping Pong**.
