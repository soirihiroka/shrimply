# After Effects에서 전환하기

After Effects 표현식은 JavaScript 또는 ExtendScript를 사용합니다. Shrimply 표현식은
[Ebi](syntax.md)를 사용합니다. 아래 예제에서는 자주 쓰이는 패턴을 Ebi로 변환하는 방법을 보여줍니다.

`value`는 표현식 적용 전의 속성 값입니다. `t`는 정확한 클립 시간입니다.
표현식에 일반 숫자가 필요할 때 Ebi는 초 단위 값을 사용합니다. 사용 가능한 입력과
함수는 [속성 표현식](expressions.md)을 참고하세요.

## 연속 움직임

초당 40도씩 회전하는 예제입니다:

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

## 변수

- `let`은 바인딩이 실행될 때 값의 스냅샷을 저장합니다. 유지하려는 값에 사용하세요.
- `mut`은 재할당할 수 있는 변수를 만듭니다.
- `sig`는 Ebi 씬에서 실시간 수식을 만듭니다. 의존하는 값이 변경되면
  시그널이 새 값을 사용합니다. 속성 표현식은 이미 각 샘플마다 실행되므로
  속성 표현식에서는 `let`과 `mut`을 사용하세요. 자세한 내용은
  [바인딩과 반응성](variables.md#bindings-and-reactivity)을 참고하세요.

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

## 위글(Wiggle)과 흔들림(Shake)

`wiggle(frequency, amount)`는 현재 값을 기준으로 변동합니다. 초 단위 시간에
빈도를 곱하세요. `shake` 결과에 크기를 곱한 뒤 현재 값에 더하면 됩니다.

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

2D 속성에서는 각 축에 고유한 시드를 지정하세요:

```ebi
[
  x + shake(t * 5, 0) * 20,
  y + shake(t * 5, 1) * 20
]
```

## 진동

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

## 값 재매핑

진행률 값을 범위 내로 제한한 `lerp`가 `linear`를 대체합니다. 다음은 2초 동안
0에서 100으로 이동하는 예제입니다:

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

## 조건문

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

## Shrimply에서 지원하지 않는 기능

`thisComp`, `thisLayer` 또는 다른 속성으로의 링크는 없습니다.
표현식은 키프레임을 읽을 수 없으므로 `loopIn()`, `loopOut()`,
`valueAtTime()` 같은 함수도 호출할 대상이 없습니다.

반복 전략을 지원하는 클립을 반복하려면 인스펙터에서 **옵션 → 반복**을 열고
**전략**을 **반복** 또는 **핑퐁**으로 설정하세요.
