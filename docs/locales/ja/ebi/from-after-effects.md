# After Effects からの移行

After Effects のエクスプレッションは JavaScript または ExtendScript を使用しますが、Shrimply のエクスプレッションは [Ebi](syntax.md) を使用します。以下の例では、よくあるパターンの書き換え方を紹介します。

`value` はエクスプレッション適用前のプロパティ値です。`t` は正確なクリップ時間です。式が通常の数値を必要とする場合、Ebi は秒単位の値を使用します。利用可能な入力や関数については、[プロパティエクスプレッション](expressions.md) を参照してください。

## 連続的なモーション

1 秒あたり 40 度回転させる例：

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

## 変数

- `let` はバインディングの実行時に値のスナップショットを取得します。保持しておきたい値に使用します。
- `mut` は再代入可能な変数を作成します。
- `sig` は Ebi シーン内にリアクティブな数式を作成します。依存する値が変化すると、シグナルは新しい値を使用します。プロパティエクスプレッションは各サンプル時点で自動的に実行されるため、プロパティエクスプレッションでは `let` と `mut` を使用してください。詳しくは [バインディングとリアクティビティ](variables.md#bindings-and-reactivity) を参照してください。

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

## wiggle と shake

`wiggle(frequency, amount)` は現在の値を中心に値を変動させます。秒単位の時間に周波数を掛け、`shake` の結果に振幅を掛けて現在の値に加算します。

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

2D プロパティの場合は、各軸に個別のシードを指定します：

```ebi
[
  x + shake(t * 5, 0) * 20,
  y + shake(t * 5, 1) * 20
]
```

## 振動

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

## 値のリマッピング

`linear` の代わりに、クランプした進行度を使った `lerp` を使用します。2 秒かけて 0 から 100 へ移動する例：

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

## 条件分岐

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

## Shrimply に存在しない機能

`thisComp`、`thisLayer`、および他のプロパティへのリンクはありません。また、エクスプレッションからキーフレームを読み取ることはできないため、`loopIn()`、`loopOut()`、`valueAtTime()` に相当する機能はありません。

リピート方式に対応したクリップをループするには、インスペクターで **オプション → リピート** を開き、**方式** を **リピート** または **ピンポン** に設定します。
