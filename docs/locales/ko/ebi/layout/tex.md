# 수식

`Tex`는 [KaTeX 문법](https://katex.org/docs/supported)을 지원하는 [RaTeX](https://github.com/erweixin/RaTeX)를 사용하여 [Box](../layout.md) 안에 수학 표기법을 조판합니다.

```ebi-demo-open
let equation = <Tex font_size={24pt} x_align={Align.Center} y_align={Align.Center}>
    \mathbf{A} = \begin{pmatrix} x^2 & \alpha \\ \beta & \frac{1}{2} \end{pmatrix}
</Tex>
equation.write(duration=750ms)
equation.select(part=r"\\alpha", color=Color("blue2"), duration=350ms)
wait(350ms)
equation.edit(r"\\sqrt{y_1}", part=r"\\alpha", duration=900ms)
wait(650ms)
```

## 조판 및 글꼴

- 여러 줄 LaTeX는 `<Tex>...</Tex>`의 XML 본문으로 직접 작성하세요. 문자열 표현식을 전달할 때는 중괄호가 그대로 유지되도록 raw 문자열(`r"..."`)을 사용하고 `Tex(r"\\sum_{i=1}^n i")`처럼 각 LaTeX 백슬래시를 두 번 써야 합니다.
- `Tex`는 기본적으로 디스플레이 스타일(`display=true`)을 사용합니다. 인라인 수식은 `$...$` / `\(...\)`로 감싸거나 `display=false`를 전달하세요.
- `font_size`는 수식 크기를 조절하고, `color`는 수식 잉크 색상을 설정하며, `fill`, `padding`, 정렬은 감싸는 `Box`를 구성합니다.
- 스타일이 지정되지 않은 글리프에 대해 `font`를 `"math"`(기본값), `"serif"`, `"sans-serif"`, `"monospace"` 중 하나로, `font_weight`를 `400`(보통) 또는 `700`(굵게)으로 설정할 수 있습니다. `\mathcal{F}`와 `\mathbb{R}` 같은 명시적 LaTeX 명령은 항상 전용 기호 서체를 사용합니다.

## 조각 선택 및 편집

- `equation.select(part=r"\\alpha", color=Color("blue2"))`를 호출해 완전한 부분 식(`x^2`, `\alpha`, `\frac{1}{2}` 등)에 색을 입히고, `equation.select()`로 강조를 해제할 수 있습니다. 소스 순서상 두 번째 일치를 대상으로 하려면 `occurrence=2`를 전달하세요.
- 전체 식을 교체하려면 `equation.edit(new_formula)`를 호출하고, 단일 조각만 교체하려면 `part=...`(및 선택적으로 `occurrence=...`)를 추가하세요. 변경되지 않은 조각은 재배치된 위치로 부드럽게 이동하고, 구분 기호는 연속적으로 크기가 조정되며, 제거된 부분이 사라진 뒤 새 부분이 나타나고 활성 선택 영역은 자동으로 해제됩니다.

## 편집 간 항 매칭

이전 수식과 새 수식 사이의 항이 어떻게 대응할지 지정하려면 `equation.edit(...)`에 `matches=[{from=..., to=...}]`를 전달하세요. 일반 문자열은 첫 번째 출현을 선택하고, `{part="x", occurrence=2}`는 특정 출현을 선택합니다. 양쪽에서 매칭되는 조각은 표시되고 완전하며 서로 겹치지 않아야 합니다.

```ebi-scene
../scenes/tex_matching.ebi
```
