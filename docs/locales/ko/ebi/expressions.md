# 속성 표현식

인스펙터 속성 옆의 코드 버튼을 사용하면 [Ebi](syntax.md)로 해당 속성을 제어할 수 있습니다.
표현식은 속성의 일반 값이나 키프레임이 적용된 `value`를 입력으로 받아 현재 클립
시간에서 평가되며, 마지막 표현식의 결과가 새 값이 됩니다.

```ebi
value + sin(t)
```

데스크톱에서 표현식을 편집할 때 인라인 AI 자동 완성을 사용하려면
[GitHub Copilot 연동](../editor/integrations/copilot.md)을 참고하세요.

## 표현식 작성

스크립트에 분기가 있을 때는 `return`을 사용하세요. 조건을 감싸는 괄호는 선택 사항입니다:

```ebi
if t < 1s {
    return value
} else if t < 2s {
    return value * 2
}
value * 3
```

값을 선택하려면 `condition ? yes : no`를 사용하세요. 선택된 분기만 실행됩니다:

```ebi
t < 1 ? 0 : 100
```

속성 표현식은 수학 연산, 리스트, 타입이 지정된 함수, 지역 변수, 그리고 [공유 값](variables.md#sharing-values-between-clips)을 지원합니다. 씬 구성, 애니메이션 스케줄링, 리소스 읽기 및 가져오기를 사용하려면 [Ebi 씬](elements.md)이 필요합니다.

예를 들어, 이 표현식을 **Position**에 적용해 보세요. **Signals**에서 **Gain**을 원하는 거리로 설정하고 **Level source**로 `wave` 같은 숫자 내보내기를 선택합니다. 로컬 기본값으로는 클립이 오른쪽으로 25픽셀 이동합니다. 다른 표현식과 씬에서 `offset`을 소스로 사용할 수 있습니다.

```ebi
sig level = reflect(0.25)
let gain = reflect(100)
export sig offset = level * gain
value + [offset, 0]
```

키프레임이 설정된 숫자 속성을 변경하지 않고 공유하려면 첫 번째 줄에 `export sig amount = value`를, 마지막 줄에 `value`를 작성하세요.

## 속성 값

* 숫자는 `value`와 `x`를 노출합니다.
* 2D 및 3D 벡터는 `value`를 고정 크기 숫자 리스트로 노출하며 `x`, `y`,
  그리고 (3D의 경우) `z`를 제공합니다. 같은 크기의 리스트를 반환하세요.
* 색상은 `Color`와 `0..1` 범위의 `r`, `g`, `b`, `a` 채널을 노출합니다.
  `Rgb(r, g, b, alpha=0.5)` 또는 `Hsv(120deg, 0.8, 1)` 같은 Ebi 색상을 반환하세요.
* 불리언과 텍스트는 `Bool` 및 `String`을 반환합니다. 이산 선택 항목의 경우
  해당 옵션 키를 문자열로 반환하세요.

애니메이션이 적용된 위치에 벡터를 직접 더할 수 있습니다:

```ebi
value + [0, sin(t * 4) * 20]
```

## 프로젝트 값과 시간

* `t`는 클립의 표현식 시간입니다(`time`과 `local_t`는 별칭입니다).
  이 값들과 `duration`은 Ebi의 정확한 `Duration` 타입을 사용하며,
  `Number`로 사용될 때 초 단위로 변환됩니다.
* `fps`는 정확한 `Rate` 타입을 사용하는 유효 프레임 속도입니다.
  지속 시간에 `fps`를 곱하면 프레임 수가 됩니다.
* `canvas_width`와 `canvas_height`는 프로젝트 캔버스 크기를 제공합니다.
  `media_width`와 `media_height`(`source_width` / `source_height` 별칭)는
  소스 크기를 제공하며, 소스가 없으면 캔버스 크기로 대체됩니다.
* `seed`는 현재 항목과 시간에 대한 결정론적 정수입니다.

`frame_index(t, fps)`는 해당 시간이 속한 프레임 인덱스를 반환합니다.
`timecode(frame, fps, drop_frame=false)`는 음이 아닌 프레임을 SMPTE 타임코드
형식으로 변환하며, `timecode_parts`는 `{hours, minutes, seconds, frames}`를 반환합니다:

```ebi
timecode(frame_index(t, fps), fps, drop_frame=true)
```

## 수학 및 오디오

`sin`, `cos`, `tan`은 라디안 또는 `45deg` 같은 각도를 인자로 받습니다.
`lerp(a, b, progress)`는 숫자나 길이가 같은 숫자 리스트를 보간합니다. `trunc`는
숫자의 소수 부분을 버립니다.

`random()`은 `[-1, 1)` 범위의 결정론적 샘플을 반환합니다. `shake()`는
현재 시간에서 부드러운 노이즈를 생성합니다. 속도를 제어하려면 무차원 위상을 전달하고,
각 축을 독립적으로 움직이려면 서로 다른 시드를 전달하세요:

```ebi
let phase = t * 8
value + [shake(phase, 0), shake(phase, 1)] * 12
```

`vol()`은 전체 오디오 믹스의 현재 피크 진폭을 `0..1` 범위로 반환합니다.
`vol([0, 2])`는 0부터 시작하는 인덱스로 오디오 트랙을 선택합니다. `mouth()`와
`mouth([0, 2])`도 동일한 트랙 선택 규칙을 따릅니다. 자세한 내용은 [립싱크](lip-sync.md)를 참고하세요.

## 오류

표현식이 비어 있거나, 비활성화되어 있거나, 실패하거나, 잘못된 타입을 반환하면
Shrimply는 속성의 일반 값 또는 키프레임 값으로 되돌아갑니다.
