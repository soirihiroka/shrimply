# 차트

`Axes()` 또는 `NumberPlane()`으로 좌표계를 구성한 뒤, 곡선, 산점도, 분포,
히트맵 또는 3D 곡면을 Ebi 요소로 마운트하세요.

```ebi-demo-open
let ax = NumberPlane(x_range=[-6, 6, 2], y_range=[-2, 2, 1])
let amplitude = reflect(1)
fn wave(x: Number, phase: Number): Number {
    return amplitude * sin(x + phase)
}
mut phase = 0
<Plot axes={ax}>
    {ax.plot(wave, parameter=phase, fill=Color("blue2"))}
    {ax.scatter([[0, wave(0, phase)]], radius=4pt, fill=Color("orange3"))}
</Plot>
animate(phase, to=TAU, duration=3s, ease="linear")
```

`[min, max, step]` 범위에서 `step`은 축의 눈금 간격과 플롯 함수의 샘플링
간격을 설정합니다. `x_length`와 `y_length`에는 `320pt` 같은 길이 값을
지정합니다.

## 공유 스케일, 범주 및 날짜

`Grid(spans=...)`와 공유 `Axis`를 사용하여 여러 패널 간에 `LinearScale`,
`CategoryScale` 또는 `DateTimeScale` 인스턴스를 공유하면 값이 깔끔하게
정렬됩니다.

```ebi-scene
scenes/scales.ebi
```

- `scale_input(scale, text)`은 범주나 타임스탬프 문자열을 숫자 데이터 좌표로
  변환하고, `scale_value(scale, value)`는 데이터 값을 포인트 위치에
  매핑합니다.
- `CategoryScale(domain=["North", "South"], range=[-72pt, 72pt])`는 `0`부터
  시작하는 동일한 너비의 밴드 중앙에 범주를 배치합니다.
- `DateTimeScale`은 `YYYY-MM-DD` 날짜나 UTC 기준 RFC 3339 타임스탬프를
  허용하며, `Axis` 눈금은 `format="%Y-%m-%d"` 또는 `"%H:%M:%S%.3f"`로 서식을
  지정합니다.

## 히트맵과 등고선

`Heatmap`, `ContourPlot`, `Histogram2D`, `Hexbin`은 `ColorScale`(`palette`:
`"viridis"`, `"plasma"`, `"inferno"`, `"magma"`, `"turbo"`, `"coolwarm"` 또는
`"gray"`, `normalization`: `"linear"` 또는 `"log"`)과 선택적 `ColorBar`를
통해 2D 데이터를 매핑합니다(`color_value(scale, value)`로 색상을 직접 샘플링할
수 있습니다).

```ebi-scene
scenes/heatmap.ebi
```

| 차트 | 입력 데이터 |
| --- | --- |
| `Heatmap` | 숫자 행으로 구성된 직사각형 행렬(셀당 하나의 값). |
| `ContourPlot` | 오름차순 `levels`를 가진 2×2 이상 샘플 격자(`filled=true`로 대역 채우기). |
| `Histogram2D` | `bins=[columns, rows]`로 구간화된 `{x, y}` 레코드. |
| `Hexbin` | 이중 오프셋 육각형 격자로 구간화된 `{x, y}` 레코드. |

## 차트 가이드

- <span id="plot-functions-data-and-annotations"></span>[함수와 데이터](charts/functions-and-data.md): 2D 축, 곡선, 변형 가능한 격자, 다중 트레이스 플롯 및 라이브 시그널.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[분포와 시리즈](charts/distributions.md): 히스토그램, 밀도 추정, 박스/바이올린 플롯 및 다중 시리즈 차트.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[3D 플롯과 필드](charts/3d-plots.md): `ThreeDAxes`, 곡면, 유선 및 벡터장.
