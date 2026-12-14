# Z After Effects

Wyrażenia w After Effects używają języków JavaScript lub ExtendScript. Wyrażenia w Shrimply
korzystają z języka [Ebi](syntax.md). Poniższe przykłady tłumaczą typowe wzorce.

`value` to wartość właściwości przed wykonaniem wyrażenia. `t` to dokładny czas klipu.
Gdy wyrażenie potrzebuje zwykłej liczby, Ebi używa jego wartości w sekundach. Zobacz
[Wyrażenia właściwości](expressions.md), aby poznać dostępne dane wejściowe i funkcje.

## Ruch ciągły

Ten przykład obraca obiekt o 40 stopni na sekundę:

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

## Zmienne

- `let` zapisuje wartość w momencie uruchomienia wiązania. Używaj go do wartości, które chcesz zachować.
- `mut` tworzy zmienną, do której możesz przypisać nową wartość.
- `sig` tworzy dynamiczną formułę w scenie Ebi. Gdy zmieni się wartość, od której zależy,
  sygnał używa nowej wartości. Wyrażenia właściwości i tak wykonują się
  dla każdej próbki, więc używaj w nich `let` i `mut`. Zobacz
  [Wiązania i reaktywność](variables.md#bindings-and-reactivity).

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

## Wiggle i shake

`wiggle(frequency, amount)` zmienia wartość wokół bieżącej wartości. Pomnóż
czas w sekundach przez częstotliwość. Przeskaluj wynik `shake` przez
amplitudę i dodaj go do bieżącej wartości.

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

Dla właściwości 2D przypisz każdej osi własne ziarno:

```ebi
[
  x + shake(t * 5, 0) * 20,
  y + shake(t * 5, 1) * 20
]
```

## Oscylacja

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

## Mapowanie wartości

`lerp` z ograniczoną wartością postępu zastępuje `linear`. Ten przykład przesuwa wartość od
0 do 100 w ciągu dwóch sekund:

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

## Warunki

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

## Czego nie ma w Shrimply

Nie ma obiektów `thisComp`, `thisLayer` ani odwołań do innych właściwości.
Wyrażenia nie mogą odczytywać klatek kluczowych, więc funkcje `loopIn()`, `loopOut()` i
`valueAtTime()` nie mają odpowiednika.

Aby zapętlić klip obsługujący strategię powtarzania, otwórz **Opcje → Powtarzanie** w inspektorze
i ustaw **Strategia** na **Powtarzaj** lub **Ping-pong**.
