# Manim

Shrimply는 [3b1b Manim](https://github.com/3b1b/manim) 씬을 타임라인에 배치할 수 있습니다. 씬은 프로젝트 캔버스 크기와 프레임 속도에 맞춰 투명한 배경으로 렌더링됩니다.

Manim 파일은 실행 전에 승인이 필요합니다. [소스 신뢰](../integrations.md#source-trust)를 참조하세요.

Manim 씬은 로컬 데스크톱 프로젝트에서만 작동하며 공유 [Project Server](../../servers/project-server.md) 프로젝트나 [웹 편집기](../web.md)와는 호환되지 않습니다. Manim은 로컬 파일에 대해 Python을 직접 실행하며 인접 모듈이나 외부 에셋을 가져올 수 있으므로 공유 프로젝트에 추가하기 전에 Manim 씬을 미디어 파일로 렌더링하세요.

## 씬 만들기

Shrimply는 고정된 버전의 ManimGL을 사용합니다. Windows와 Flatpak에서는 처음으로 Manim 씬을 열 때 Shrimply가 Manim 환경을 다운로드하여 오프라인 사용을 위해 캐시합니다. Windows에서는 가능한 경우 `UV` 환경 변수 또는 `PATH`의 `uv`를 사용합니다. 그렇지 않으면 Shrimply가 `uv.exe`를 다운로드 및 검증하여 `%LOCALAPPDATA%\Shrimply\uv`에 보관합니다.

씬 파일은 `manimlib`를 임포트하고 하나 이상의 `Scene` 서브클래스를 정의합니다.

```python
from manimlib import *


class HelloShrimply(Scene):
    def construct(self):
        square = Square()
        circle = Circle()
        circle.set_fill(BLUE, opacity=0.5)

        self.play(ShowCreation(square))
        self.wait()
        self.play(ReplacementTransform(square, circle))
        self.wait()
```

씬의 `play` 및 `wait` 호출이 재생 길이를 결정합니다. 씬이 로드된 후 Shrimply는 타임라인 항목을 해당 길이로 업데이트합니다. `play`나 `wait` 호출이 없는 씬은 단일 정지 프레임이 됩니다.

## 씬 가져오기 및 편집

**미디어 가져오기…**를 사용하여 `.py` 파일을 비디오 트랙으로 가져오거나 타임라인으로 드래그하세요. 항목을 선택하면 인스펙터에서 Manim 컨트롤을 열 수 있습니다.

파일에 여러 씬 클래스가 정의되어 있는 경우 **Scene** 컨트롤에서 하나를 선택하세요. 씬을 변경하면 이전에 선택한 씬의 매개변수 값이 지워집니다. **앤티앨리어싱**은 가장자리를 부드럽게 처리하지만 시간이 더 오래 걸립니다.

Python 소스를 편집한 후 Manim 인스펙터에서 새로고침 버튼을 클릭하여 씬을 다시 빌드하고 씬 목록과 매개변수를 새로 고치세요. Python 오류는 동일한 인스펙터에 표시됩니다.

## 인스펙터에 매개변수 노출하기

`shrimply_manim`은 Python 값을 인스펙터 컨트롤로 변환합니다. 각 호출은 Shrimply에서 설정한 값을 반환하거나, 설정되지 않은 경우 기본값을 반환합니다. Shrimply는 씬을 로드할 때 `shrimply_manim`을 제공합니다. 이는 업스트림 Manim의 일부가 아닙니다.

각 씬이 자체 컨트롤만 노출하도록 `construct` 내부에서 함수를 호출하세요:

```python
from fractions import Fraction

from manimlib import *
from shrimply_manim import use_color, use_fraction, use_float, use_option


class ReflectedScene(Scene):
    def construct(self):
        radius = use_float(
            1.0,
            min=0.25,
            max=3.0,
            step=0.25,
            key="radius",
            label="Radius",
        )
        color = use_color("blue3", key="color", label="Color")
        entrance = use_option(
            ["Draw", "Fade"],
            key="entrance",
            label="Entrance",
        )
        hold = use_fraction(
            Fraction(1, 2),
            key="hold",
            label="Hold time",
        )

        circle = Circle(radius=radius)
        circle.set_fill(color, opacity=0.5)
        if entrance == "Draw":
            self.play(ShowCreation(circle))
        else:
            self.play(FadeIn(circle))
        self.wait(hold)
```

### 사용 가능한 컨트롤

| 함수 | 인스펙터 컨트롤 | 유용한 옵션 |
| --- | --- | --- |
| `use_int(default=0)` | 정수 입력 필드 | `min`, `max` 및 양수 `step` |
| `use_float(default=0.0)` | 소수 입력 필드 | `min`, `max` 및 양수 `step` |
| `use_fraction(default=Fraction(0))` | 정확한 소수 입력 필드 | 지속 시간 등 정확한 값을 유지해야 하는 경우에 사용 |
| `use_color(default="blue3")` | 색상 선택기 | `#RRGGBB` 값 또는 `blue1`부터 `blue5`까지의 Adwaita 색상(green, yellow, orange, red, purple, brown, light, dark에도 동일하게 적용) |
| `use_option(options, default=None)` | 선택 메뉴 | 중복 없는 비어 있지 않은 문자열 시퀀스. `default`를 생략하면 첫 번째 항목이 기본값이 됩니다 |
| `use_bool(default=False)` | 스위치 | `True` 또는 `False` |
| `use_string(default="")` | 한 줄 텍스트 입력 필드 | 임의의 문자열 |

모든 함수는 키워드 전용 `key` 및 `label` 인수도 받습니다. `label`은 인스펙터에 표시되는 이름입니다. `key`는 프로젝트에 값을 저장하는 데 사용되는 고유 식별자입니다.

### 매개변수 가이드라인

* 모든 매개변수에 명시적이고 고유한 `key`를 지정하세요. 자동 생성된 키는 호출 순서를 따르므로 매개변수를 추가하거나 이동하면 저장된 값이 잘못된 컨트롤에 연결될 수 있습니다.
* 다른 매개변수가 변경될 때 인스펙터 구성이 유지되도록 호출을 조건문 없이 안정적인 순서로 유지하세요.
* 키의 타입은 고정된 것으로 취급하세요. 타입이 변경되면 새 키를 선택하거나 인스펙터에서 매개변수를 초기화하세요.
* 씬이 임포트하는 형제 모듈을 포함하여 모듈 범위에 있는 매개변수는 파일의 모든 씬에 표시됩니다. 씬별 값은 `construct` 안에 두어야 합니다.
