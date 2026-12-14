# 차트

그래프에는 `Axes()`를, 격자에는 `NumberPlane()`을 사용하여 시작하세요. 동일한 좌표계로
곡선, 마커, 안내선, 레이블을 배치할 수 있습니다. 이러한 시각 요소들은 배치하고
애니메이션할 수 있는 Ebi 요소입니다.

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

**Amplitude**를 변경하여 곡선과 마커가 함께 움직이는 모습을 확인해 보세요. 두 요소는
동일한 시그널에서 좌표를 파생합니다. `Plot`을 이동하면 축과 모든 자식 요소가 함께
이동합니다. 각 시리즈는 독립적인 요소로 마운트하고 애니메이션할 수도 있습니다.
플롯은 별도의 `x_range`를 지정하지 않는 한 x축 범위를 사용합니다. 축에서 세 번째 범위
값은 눈금 간격(tick step)입니다. 플롯의 샘플링 범위에서는 샘플링 간격을 제어합니다.
`320pt` 같은 Ebi 길이는 `x_length`와 `y_length`를 설정합니다.

## 차트 가이드

- <span id="plot-functions-data-and-annotations"></span>[함수와 데이터](charts/functions-and-data.md)에서는 축, 곡선, 점, 주석을 다룹니다.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[분포](charts/distributions.md)에서는 히스토그램, 밀도 추정, 통계 플롯을 다룹니다.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[3D 플롯](charts/3d-plots.md)에서는 3D 궤적, 곡면, 유동장, 벡터장을 다룹니다.
