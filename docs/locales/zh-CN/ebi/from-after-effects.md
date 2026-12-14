# 从 After Effects 迁移

After Effects 表达式使用 JavaScript 或 ExtendScript，而 Shrimply 表达式使用 [Ebi](syntax.md)。以下示例对常见模式进行了对照转换。

`value` 是应用表达式之前的属性值。`t` 是精确的片段时间。当表达式需要普通数值时，Ebi 会使用其以秒为单位的值。有关可用的输入和函数，请参阅 [属性表达式](expressions.md)。

## 连续运动

此表达式实现每秒旋转 40 度：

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

## 变量

- `let` 会在绑定运行时获取一次快照。适用于希望保持不变的值。
- `mut` 用于创建可重新赋值的变量。
- `sig` 用于在 Ebi 场景中创建实时公式。当其依赖的值发生变化时，信号会使用新值。属性表达式本身就会在每次采样时运行，因此在属性表达式中请使用 `let` 和 `mut`。请参阅 [绑定与响应式](variables.md#bindings-and-reactivity)。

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

## 摆动与抖动

`wiggle(frequency, amount)` 会在当前值附近波动。将时间（秒）乘以频率，再将 `shake` 的结果乘以幅度并加到当前值上即可。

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

对于二维属性，请为每个轴指定各自的种子：

```ebi
[
  x + shake(t * 5, 0) * 20,
  y + shake(t * 5, 1) * 20
]
```

## 振荡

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

## 重映射数值

可以使用带钳位进度值的 `lerp` 替代 `linear`。此表达式会在两秒内从 0 移动到 100：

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

## 条件判断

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

## Shrimply 中没有的功能

Shrimply 中没有 `thisComp`、`thisLayer`，也不支持链接到其他属性。表达式无法读取关键帧，因此也没有可调用的 `loopIn()`、`loopOut()` 和 `valueAtTime()`。

要循环播放支持重复策略的片段，请在检查器中打开 **选项 → 重复**，并将 **策略** 设置为 **重复** 或 **往复**。
