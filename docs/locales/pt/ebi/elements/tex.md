# Tex

`Tex` compõe expressões matemáticas em um Box. Ele usa [RaTeX](https://github.com/erweixin/RaTeX)
e oferece suporte à [sintaxe do KaTeX](https://katex.org/docs/supported).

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

Use um corpo de marcação literal para expressões matemáticas de várias linhas. Em strings do Ebi, prefixe a string
com `r` para preservar as chaves e escreva duas barras invertidas para cada barra invertida do LaTeX,
como em `Tex(r"\\sum_{i=1}^n i")`. O Ebi usa o estilo de exibição por padrão.
Cifrões simples ou `\(…\)` selecionam o estilo em linha. Use `display=false` para definir
o estilo em linha explicitamente. `font_size` define o tamanho da fórmula, `color` define a cor do
traço da fórmula e `fill` define o fundo do Box. Opções de Box, como preenchimento interno e alinhamento,
aplicam-se à fórmula inteira.

Defina `font` como `"math"` (o padrão), `"serif"`, `"sans-serif"` ou `"monospace"`.
`font_weight` seleciona o peso incluído mais próximo, com `400` para regular e
`700` para negrito. Essas configurações aplicam-se a glifos matemáticos sem estilo. Símbolos não cobertos
usam sua fonte matemática padrão, e a fonte monoespaçada incluída tem apenas um peso.
Use comandos como `\mathcal{F}` e `\mathbb{R}` para estilizar símbolos individuais.

Use `.select(part=...)` para destacar um fragmento matemático e `.select()` para limpar
o destaque. Passe uma nova fórmula para `.edit(...)` para substituí-la por completo, ou adicione
`part=` para substituir um fragmento. `occurrence=2` seleciona o segundo fragmento
correspondente na ordem do código-fonte. Selecione um fragmento completo, como `x^2`, `\alpha`
ou `\frac{1}{2}`. As edições mantêm os fragmentos inalterados juntos enquanto a equação
é reorganizada. Os delimitadores são redimensionados com a fórmula, e o novo traço surge gradualmente após
o traço antigo desaparecer. Uma edição limpa a seleção.
