# Tex

`Tex` compone expresiones matemáticas en un Box. Utiliza [RaTeX](https://github.com/erweixin/RaTeX)
y admite la [sintaxis de KaTeX](https://katex.org/docs/supported).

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

Usa un cuerpo de marcado literal para expresiones matemáticas de varias líneas. En las cadenas de Ebi, antepón `r` a la cadena para conservar las llaves y escribe dos barras invertidas por cada barra invertida de LaTeX, como en `Tex(r"\\sum_{i=1}^n i")`. Ebi usa el estilo de visualización de forma predeterminada. Los signos de dólar simples o `\(…\)` seleccionan el estilo en línea. Usa `display=false` para establecer el estilo en línea explícitamente. `font_size` define el tamaño de la fórmula, `color` establece el color de la tinta de la fórmula y `fill` define el fondo del Box. Las opciones de Box, como el relleno interno y la alineación, se aplican a toda la fórmula.

Establece `font` en `"math"` (el valor predeterminado), `"serif"`, `"sans-serif"` o `"monospace"`. `font_weight` selecciona el grosor incluido más cercano, con `400` para normal y `700` para negrita. Estos ajustes se aplican a los glifos matemáticos sin estilo. Los símbolos no cubiertos usan su tipografía matemática estándar, y la tipografía monoespaciada incluida tiene un único grosor. Usa comandos como `\mathcal{F}` y `\mathbb{R}` para dar estilo a símbolos individuales.

Usa `.select(part=...)` para resaltar un fragmento matemático y `.select()` para quitar el resaltado. Pasa a `.edit(...)` una fórmula nueva para reemplazarla por completo, o añade `part=` para reemplazar un solo fragmento. `occurrence=2` apunta al segundo fragmento coincidente según el orden en el código fuente. Selecciona un fragmento completo, como `x^2`, `\alpha` o `\frac{1}{2}`. Las ediciones mantienen juntos los fragmentos sin cambios mientras la ecuación se reajusta. Los delimitadores cambian de tamaño con la fórmula y la tinta de reemplazo aparece gradualmente después de que la tinta anterior se desvanece. Una edición borra la selección.
