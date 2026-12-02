# From After Effects

After Effects expressions use JavaScript or ExtendScript. Shrimply expressions
use [Ebi](../ebi/language.md). The examples below translate common patterns.

`value` is the property before the expression. `time`, `t`, and `local_t`
are exact durations. Divide by `1s` for a number in seconds. See
[Property Expressions](expressions.md) for the available inputs and functions.

## Continuous motion

This rotates by 40 degrees per second:

<div class="code-tabs">

<details name="comparison-1" open>
<summary>After Effects</summary>

```javascript
time * 40
```

</details>

<details name="comparison-1">
<summary>Shrimply</summary>

```ebi
time / 1s * 40
```

</details>

</div>

## Variables

Use `mut` for a variable you intend to reassign.

<div class="code-tabs">

<details name="comparison-2" open>
<summary>After Effects</summary>

```javascript
speed = 40;
speed = 20;
time * speed
```

</details>

<details name="comparison-2">
<summary>Shrimply</summary>

```ebi
mut speed = 40
speed = 20
time / 1s * speed
```

</details>

</div>

## Wiggle and shake

`wiggle(frequency, amount)` varies around the current value. Multiply
`time` by the frequency, multiply `shake` by the amount, and add it to
the value:

<div class="code-tabs">

<details name="comparison-3" open>
<summary>After Effects</summary>

```javascript
wiggle(5, 20)
```

</details>

<details name="comparison-3">
<summary>Shrimply</summary>

```ebi
value + shake(time / 1s * 5) * 20
```

</details>

</div>

For a 2D property, give each axis its own seed:

```ebi
[
  x + shake(time / 1s * 5, 0) * 20,
  y + shake(time / 1s * 5, 1) * 20
]
```

## Oscillation

<div class="code-tabs">

<details name="comparison-4" open>
<summary>After Effects</summary>

```javascript
value + Math.sin(time * 4) * 20
```

</details>

<details name="comparison-4">
<summary>Shrimply</summary>

```ebi
value + sin(time / 1s * 4) * 20
```

</details>

</div>

## Remapping values

`lerp` with a clamped progress value replaces `linear`. This moves from
0 to 100 over two seconds:

<div class="code-tabs">

<details name="comparison-5" open>
<summary>After Effects</summary>

```javascript
linear(time, 0, 2, 0, 100)
```

</details>

<details name="comparison-5">
<summary>Shrimply</summary>

```ebi
lerp(0, 100, clamp(time / 2s, 0, 1))
```

</details>

</div>

## Conditions

<div class="code-tabs">

<details name="comparison-6" open>
<summary>After Effects</summary>

```javascript
time < 1 ? 0 : 100
```

</details>

<details name="comparison-6">
<summary>Shrimply</summary>

```ebi
if time < 1s {
    return 0
}
100
```

</details>

</div>

## What Shrimply does not have

There is no `thisComp`, `thisLayer`, or link to another property.
Expressions cannot read keyframes, so `loopIn()`, `loopOut()`, and
`valueAtTime()` have nothing to call.

To loop a clip, open Playback → Repeat in the inspector
and set <span class="guilabel">Strategy</span> to <span class="guilabel">Repeat</span> or <span class="guilabel">Ping Pong</span>.
