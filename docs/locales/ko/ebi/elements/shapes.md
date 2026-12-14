# 도형과 아이콘

선, 호, 원, 닫힌 도형을 그리려면 `Path`를 사용하세요. 모든 세그먼트는 이전 끝점에서 시작합니다. 선은 `to`로 끝점을 지정하고, 호는 `center`와 `sweep`을 지정합니다. 현재 지점에서 중심까지의 거리가 반지름이 됩니다. 양수 각도는 시계 방향으로, 음수 각도는 반시계 방향으로 회전하며 360도는 완전한 원을 만듭니다.

```ebi-demo-open
Path(start = [-52pt, -24pt], segments = [
    {to = [0pt, -24pt]},
    {center = [0pt, 0pt], sweep = 90deg},
    {to = [24pt, 32pt]},
], width = 6pt, cap = "round", fill = Color("blue2"))

Path(position = [95pt, 0pt], start = [24pt, 0pt],
    segments = [{center = [0pt, 0pt], sweep = 360deg}],
    closed = true, fill = Color("purple3"))
```

열린 경로는 기본적으로 1pt 획(stroke)을 사용합니다. 두께를 변경하려면 `width`를 설정하세요. 닫힌 경로는 시작점과 끝점을 연결하며, 획 두께를 지정하지 않는 한 내부 영역을 채웁니다. `cap`은 `"butt"`(기본값), `"round"`, `"square"`를 받으며, `join`은 `"round"`(기본값), `"bevel"`, `"miter"`를 받습니다.

채우기에는 [색상과 그라데이션](../types/colors.md)을 사용하고, 경로를 이동하거나 드러내려면 [애니메이션 메서드](../animation.md#animation-methods)를 사용하세요. 레이아웃이나 둥근 모서리도 필요한 사각형 요소에는 `Box`를 사용하세요.

## 아이콘

기본 제공 아이콘 세트에서 아이콘을 그리려면 `Icon`을 사용하세요. 획을 포함해 아트워크에 색상을 입히려면 `fill`이나 그라데이션 유틸리티를 사용하세요. 아이콘은 벡터 경로이므로 장면에 맞춰 크기가 조절됩니다.

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | 아트워크 | `variant` |
| --- | --- | --- |
| `adw` (기본값) | Adwaita 및 GNOME Icon Development Kit | `symbolic` |
| `fluent` | Microsoft Fluent UI System Icons | `regular` (기본값), `filled`, `light` |
| `material` | Google Material Symbols | `outlined` (기본값), `rounded`, `sharp`, `outlined-filled`, `rounded-filled`, `sharp-filled` |

Adwaita 이름에는 선택적으로 `-symbolic` 접미사를 붙일 수 있습니다. Fluent와 Material에서는 `mail`, `arrow_left`, `calendar_month`와 같은 이름을 사용합니다. 사용 가능 여부는 아이콘과 변형(variant)에 따라 다릅니다. API는 경로 기반 아트워크를 지원하며, 포함된 이미지나 SVG 효과가 필요한 아이콘에 대해서는 오류를 보고합니다.

아이콘은 기본적으로 원본 크기를 사용합니다. 비율에 맞게 크기를 조절하려면 `width` 또는 `height`를 설정하세요. 둘 다 설정하면 아트워크가 가로세로 비율을 유지한 채 프레임 가운데에 배치됩니다. 아이콘에는 불투명도, 회전, 크기 배율을 비롯한 일반 요소 레이아웃 및 애니메이션 속성을 사용할 수 있습니다. 또한 `Icon("search", set = "material", width = 24pt, fill = Color("blue2"))`처럼 호출할 수도 있습니다.
