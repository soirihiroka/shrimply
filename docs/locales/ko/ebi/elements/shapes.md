# 도형과 아이콘

## 벡터 경로

`Path`를 사용하여 폴리라인, 원호 및 닫힌 벡터 도형을 그릴 수 있습니다. 각 세그먼트는 이전 세그먼트가 끝난 위치에서 시작합니다. `{to = [x, y]}`는 직선을 그리고, `{center = [cx, cy], sweep = angle}`는 `center`를 중심으로 호를 그립니다(양수 각도는 시계 방향으로 회전하며 `360deg`는 완전한 원을 그립니다).

```ebi-demo-open
mut head = 0.25

Path(start=[-110pt, -24pt], segments=[
    {to=[-58pt, -24pt]},
    {center=[-58pt, 0pt], sweep=90deg},
    {to=[-34pt, 32pt]},
], width=6pt, cap="round", fill=Color("blue2"))

Path(position=[18pt, 0pt], start=[26pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, fill=Color("purple3"))

Path(position=[102pt, 0pt], start=[28pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, width=5pt, cap="round", progress=head, span=0.35, fill=Color("orange3"))

animate(head, to=1, duration=1.8s, ease="linear")
```

- 열린 경로는 기본적으로 `1pt` 스트로크(`width=1pt`)를 사용합니다. 닫힌 경로(`closed=true`)는 마지막 점을 `start`로 다시 연결하며, 명시적인 스트로크 `width`를 설정하지 않는 한 내부를 채웁니다.
- `cap`은 `"butt"`(기본값), `"round"`, `"square"`를 허용하며, `join`은 `"round"`(기본값), `"bevel"`, `"miter"`를 허용합니다.
- 스트로크가 적용된 모든 `Path`에서 `progress`(`0..1`, 기본값 `1`)는 경로 길이 대비 앞쪽 끝의 위치를 지정하고, `span`(`0..1`, 기본값 `1`)은 그 뒤에 표시되는 궤적의 길이를 제한합니다.
- [색상 또는 선형 그라데이션](../graphics.md)으로 경로 스타일을 지정하고 `create()`, `write()`, `transform_to(...)`와 같은 [애니메이션 메서드](../animation.md#animation-methods)로 애니메이션할 수 있습니다. 2D 매핑 함수로 좌표 격자와 폴리라인을 변형하려면 [변형 가능한 격자 및 경로](../charts/functions-and-data.md#deformable-grids-and-paths)를 참고하세요.

## 이동 궤적

`TracedPath(marker, window=850ms)`는 `marker.position`의 최근 `window` 구간(기본값 `1s`)을 따라 탐색 가능한 궤적을 그립니다. 마커를 위에 그리려면 궤적 뒤에 `marker`를 마운트하세요.

```ebi-scene
../scenes/traced_path.ebi
```

- 마커를 가운데 정렬(`x_align={Align.Center}`, `y_align={Align.Center}`)하고, `position`에 포인트 좌표를 사용하며, 두 요소를 최상위 수준에 두거나 고정 크기 `Box` 하나 안에 넣고 마커에 `absolute`를 지정하세요(두 요소 모두 라이브 `sig` 리스트 밖에 두어야 합니다).
- 급격한 곡선에는 `samples`(기본값 `64`)를 늘리고 `width`, `fill`, `opacity`, `cap`, `join`으로 스트로크 스타일을 지정하세요.

## 아이콘

`Icon`을 사용하여 Ebi에 번들된 아이콘 카탈로그의 확장 가능한 벡터 아트워크를 렌더링하고 `fill`이나 [그라데이션 유틸리티](../graphics.md#linear-gradients)로 색상을 입힐 수 있습니다.

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | 카탈로그 | `variant` |
| --- | --- | --- |
| `"adw"` (기본값) | Adwaita 및 GNOME Icon Development Kit | `"symbolic"` (`name`의 `-symbolic` 접미사 생략 가능) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (기본값), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (기본값), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

한쪽 치수(`width` 또는 `height`)만 설정하면 비율에 맞게 크기가 조정되며, 둘 다 설정하면 가로세로 비율을 유지한 채 해당 상자 가운데에 아이콘이 배치됩니다. `Icon("search", set="material", width=24pt, fill=Color("blue2"))`처럼 호출할 수도 있습니다.
