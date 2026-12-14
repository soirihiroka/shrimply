# Tex

`Tex`는 Box 안에 수식을 조판합니다. [RaTeX](https://github.com/erweixin/RaTeX)를 사용하며
[KaTeX 문법](https://katex.org/docs/supported)을 지원합니다.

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

여러 줄 수식에는 리터럴 마크업 본문을 사용하세요. Ebi 문자열에서는 중괄호를
유지하기 위해 문자열 앞에 `r` 접두사를 붙이고, `Tex(r"\\sum_{i=1}^n i")`처럼
각 LaTeX 백슬래시마다 백슬래시 두 개를 작성하세요. Ebi는 기본적으로 디스플레이
스타일을 사용합니다. 단일 달러 기호나 `\(…\)`는 인라인 스타일을 선택합니다.
인라인 스타일을 명시적으로 지정하려면 `display=false`를 사용하세요. `font_size`는
수식 크기를, `color`는 수식의 글자 색상을, `fill`은 Box 배경을 설정합니다.
패딩과 정렬 같은 Box 옵션은 수식 전체에 적용됩니다.

`font`는 `"math"`(기본값), `"serif"`, `"sans-serif"` 또는 `"monospace"`로
설정합니다. `font_weight`는 번들된 글꼴 중 가장 가까운 굵기를 선택하며,
`400`은 일반(regular), `700`은 굵게(bold)에 해당합니다. 이 설정은 별도 스타일이
지정되지 않은 수식 글리프에 적용됩니다. 포함되지 않은 기호는 표준 수학 글꼴을
사용하며, 번들된 고정폭(monospace) 글꼴은 단일 굵기만 제공합니다.
개별 기호에 스타일을 지정하려면 `\mathcal{F}`나 `\mathbb{R}` 같은 명령어를 사용하세요.

수식 일부를 강조하려면 `.select(part=...)`를 사용하고, 강조를 해제하려면
`.select()`를 사용하세요. 수식 전체를 교체하려면 `.edit(...)`에 새 수식을 전달하고,
한 조각만 교체하려면 `part=`를 추가하세요. `occurrence=2`는 소스 순서상 두 번째로
일치하는 조각을 대상으로 합니다. `x^2`, `\alpha`, `\frac{1}{2}`처럼 완전한
수식 조각을 선택하세요. 편집 시 수식이 재배치되더라도 변경되지 않은 조각은 그대로
유지됩니다. 구분 기호는 수식에 맞춰 크기가 조정되며, 기존 수식이 서서히 사라진 뒤
새 수식이 서서히 나타납니다. 편집을 수행하면 선택 상태가 해제됩니다.
