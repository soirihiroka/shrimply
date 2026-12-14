# 커브

```ebi-demo-open
let route = Curve(keys=[
    Keyframe(time=0s, value=-138pt, interpolation="linear"),
    Keyframe(time=1s, value=0pt),
    Keyframe(time=2s, value=138pt),
    Keyframe(time=3s, value=-138pt)
])
mut position_x = -138pt
let track = <Box w-300 h-4 rounded-full bg-dark3 x_align={Align.Center} y_align={Align.Center}/>
let marker = <Box w-34 h-34 rounded-full fill="green3" position={[position_x,0pt]} x_align={Align.Center} y_align={Align.Center}/>
track
marker
animate(position_x, curve=route)
```

첫 번째 키의 보간 방식을 `"hold"`로 변경해 보세요. 점이 다음 키에 도달할 때까지 첫 번째 위치에 머무릅니다. `"linear"`는 일정한 속도로 이동하며, `"bezier"`는 키들을 부드럽게 가감속하며 통과합니다.

## 키프레임 값

`Curve<T>`는 시간을 숫자 스칼라 또는 고정 크기 숫자 리스트에 매핑합니다.

```ebi-signature
curve.sample(time: Duration): T
curve.at(progress: Number): T
curve.duration(): Duration
```

`sample`은 정확한 타임스탬프를 사용하고, `at`은 정규화된 진행도 0..1을 사용합니다. 키 구간 밖의 값은 가장 가까운 끝점의 값을 유지합니다. 음수 시간은 실패합니다.

`animate`는 지속 시간과 함께 `to=`를 받거나 `curve=`를 받습니다. 커브를 사용하면 기본 지속 시간은 마지막 타임스탬프가 되며, 지속 시간을 명시하면 시간이 다시 조정됩니다. `ease`는 `curve`와 함께 사용할 수 없습니다.

## 키프레임 인수

`Keyframe(time: Duration, value: T, ...)`는 `Curve(keys=[...])`에 사용되는 레코드를 반환합니다. 모든 키는 단위와 리스트 길이가 일치해야 합니다.

| 인수 | 타입 / 기본값 | 의미 |
| --- | --- | --- |
| `time` | `Duration`; 필수 | 타임스탬프입니다. 첫 번째 키는 0이며, 이후 시간은 엄격하게 증가해야 합니다. |
| `value` | 숫자 스칼라 또는 고정 크기 숫자 리스트; 필수 | 해당 키에서의 값입니다. |
| `interpolation` | `"bezier"`(기본값), `"linear"`, `"hold"` | 이 키가 다음 키와 연결되는 방식입니다. |
| `tangents` | `"auto_clamped"`(기본값), `"auto"`, `"manual"` | 오버슈트 제한이 있는/없는 자동 핸들 또는 수동 핸들입니다. |
| `handle_in` / `handle_out` | 선택적 `{time: Duration, value: T}` | 이 키 기준의 오프셋입니다. 들어오는 시간은 0 이하, 나가는 시간은 0 이상이어야 합니다. |

Shrimply에서 편집하려면 키 리스트를 리플렉트(reflect)하세요. 커브는 2–4096개의 키, 최대 256개의 채널, 65,536개의 키/채널 구성 요소를 허용하며, 유한 지속 시간은 최대 2시간입니다. 핸들은 각 세그먼트 내에서 순서가 유지되어야 합니다.

## 기하 경로

`Curve(points=[[0,0], [10,20], [30,20]])`는 시간 축 없는 경로를 정의합니다. `at(progress)`는 경로를 따라 거리를 샘플링하고, `direction(progress)`는 접선 방향을 반환합니다. 이동 속도를 제어하려면 스칼라 진행도 값을 애니메이션하세요. 시간 기반의 `sample`, `duration` 및 `animate(curve=...)`에는 키프레임이 필요합니다.

`move_to`의 대상으로 2D 경로를 전달하세요. 첫 번째 점과 마지막 점이 요소의 시작 위치와 끝 위치를 결정합니다. 각 점에서 두 개의 `pt` 좌표 또는 두 개의 백분율을 사용하며, 전체에 걸쳐 동일한 단위를 유지해야 합니다.

```ebi
let arc = Curve(points=[[-120pt, 80pt], [0pt, -75pt], [120pt, 80pt]])
marker.move_to(arc, duration=800ms)
```

기하 경로는 기본적으로 선형 타이밍을 사용하며 `ease=`를 받을 수 있습니다. 키프레임 경로는 자체 타임스탬프와 이징(easing) 핸들을 사용합니다. 시간을 다시 조정하려면 `duration=`을 설정하세요.
