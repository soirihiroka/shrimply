# Desde After Effects

Las expresiones de After Effects usan JavaScript o ExtendScript. Las expresiones de Shrimply
usan [Ebi](syntax.md). Los siguientes ejemplos traducen patrones comunes.

`value` es la propiedad antes de la expresión. `t` es el tiempo exacto del clip.
Cuando una expresión necesita un número simple, Ebi usa su valor en segundos. Consulta
[Expresiones de propiedades](expressions.md) para ver las entradas y funciones disponibles.

## Movimiento continuo

Esto gira 40 grados por segundo:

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

## Variables

- `let` toma una instantánea cuando se ejecuta el enlace. Úsalo para los valores que quieras conservar.
- `mut` crea una variable que puedes reasignar.
- `sig` crea una fórmula en vivo en una escena de Ebi. Cuando cambia un valor del que depende,
  la señal usa el nuevo valor. Las expresiones de propiedades ya se ejecutan
  en cada muestra, así que usa `let` y `mut` en esas expresiones. Consulta
  [Enlaces y reactividad](variables.md#bindings-and-reactivity).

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

## Vibración y sacudida

`wiggle(frequency, amount)` varía alrededor del valor actual. Multiplica
el tiempo en segundos por la frecuencia. Escala el resultado de `shake` por la
cantidad y súmalo al valor actual.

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

Para una propiedad 2D, asigna a cada eje su propia semilla:

```ebi
[
  x + shake(t * 5, 0) * 20,
  y + shake(t * 5, 1) * 20
]
```

## Oscilación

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

## Reasignación de valores

`lerp` con un valor de progreso acotado reemplaza a `linear`. Esto se mueve de
0 a 100 durante dos segundos:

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

## Condiciones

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

## Lo que Shrimply no tiene

No existe `thisComp`, `thisLayer` ni enlaces a otras propiedades.
Las expresiones no pueden leer fotogramas clave, por lo que `loopIn()`, `loopOut()` y
`valueAtTime()` no tienen nada a lo que llamar.

Para reproducir en bucle un clip que admita una estrategia de repetición, abre **Opciones → Repetir** en el inspector
y establece **Estrategia** en **Repetir** o **Ping Pong**.
