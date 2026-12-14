# 從 After Effects 轉換

After Effects 運算式使用 JavaScript 或 ExtendScript，而 Shrimply 運算式則使用 [Ebi](syntax.md)。以下範例說明如何轉換常見的寫法。

`value` 是套用運算式之前的屬性值。`t` 是精確的片段時間。當運算式需要純數值時，Ebi 會使用其以秒為單位的數值。可用的輸入與函式請參閱[屬性運算式](expressions.md)。

## 連續動作

以下範例會以每秒 40 度的速度旋轉：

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

## 變數

- `let` 會在執行繫結時擷取快照。請將其用於你想保留的數值。
- `mut` 會建立可重新指派的變數。
- `sig` 會在 Ebi 場景中建立即時公式。當其相依的數值變更時，訊號會使用新的數值。屬性運算式已經會在每個取樣點執行，因此在這類運算式中請使用 `let` 與 `mut`。請參閱[繫結與響應式更新](variables.md#bindings-and-reactivity)。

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

## 晃動與震動

`wiggle(frequency, amount)` 會在目前數值周圍變化。請將以秒為單位的時間乘以頻率，再將 `shake` 的結果乘以幅度並加到目前數值上。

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

針對 2D 屬性，請為每個軸向指定各自的種子：

```ebi
[
  x + shake(t * 5, 0) * 20,
  y + shake(t * 5, 1) * 20
]
```

## 振盪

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

## 重新對應數值

搭配經過範圍限制（clamped）進度值的 `lerp` 可取代 `linear`。以下範例會在兩秒內從 0 移動到 100：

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

## 條件判斷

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

## Shrimply 未提供的功能

Shrimply 沒有 `thisComp`、`thisLayer`，也無法連結至其他屬性。運算式無法讀取關鍵影格，因此沒有對應 `loopIn()`、`loopOut()` 與 `valueAtTime()` 的函式可呼叫。

若要循環播放支援重複策略的片段，請在檢查器中開啟**選項 → 重複（Options → Repeat）**，並將**策略（Strategy）**設為**重複（Repeat）**或**來回重複（Ping Pong）**。
