# Matemática

`Tex` compõe notação matemática dentro de um [Box](../layout.md) usando [RaTeX](https://github.com/erweixin/RaTeX) com a [sintaxe do KaTeX](https://katex.org/docs/supported).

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

## Composição e fontes

- Escreva LaTeX multilinha diretamente como corpo XML de `<Tex>...</Tex>`. Ao passar uma expressão de string, use uma string raw (`r"..."`) para que as chaves permaneçam literais e duplique cada barra invertida do LaTeX, como em `Tex(r"\\sum_{i=1}^n i")`.
- `Tex` usa o estilo de exibição por padrão (`display=true`). Envolva expressões matemáticas em linha com `$...$` / `\(...\)` ou passe `display=false`.
- `font_size` dimensiona a fórmula, `color` define a cor do traço matemático e `fill`, `padding` e alinhamento configuram o `Box` envolvente.
- Defina `font` como `"math"` (padrão), `"serif"`, `"sans-serif"` ou `"monospace"`, e `font_weight` como `400` (regular) ou `700` (negrito) para glifos sem estilo. Comandos LaTeX explícitos como `\mathcal{F}` e `\mathbb{R}` sempre usam suas fontes dedicadas de símbolos.

## Selecionar e editar fragmentos

- Chame `equation.select(part=r"\\alpha", color=Color("blue2"))` para destacar uma subexpressão completa (como `x^2`, `\alpha` ou `\frac{1}{2}`), e `equation.select()` para limpar o destaque. Passe `occurrence=2` para selecionar a segunda correspondência na ordem do código-fonte.
- Chame `equation.edit(new_formula)` para substituir toda a expressão, ou adicione `part=...` (e opcionalmente `occurrence=...`) para substituir um único fragmento. Fragmentos inalterados deslizam suavemente para suas novas posições, delimitadores são redimensionados continuamente, o novo traço surge em fade após o traço removido desaparecer e qualquer seleção ativa é limpa automaticamente.

## Corresponder termos entre edições

Passe `matches=[{from=..., to=...}]` para `equation.edit(...)` para indicar como os termos correspondem entre a fórmula antiga e a nova. Uma string simples seleciona a primeira ocorrência; `{part="x", occurrence=2}` seleciona uma ocorrência específica. Os fragmentos correspondidos de cada lado devem ser visíveis, completos e disjuntos:

```ebi-scene
../scenes/tex_matching.ebi
```
