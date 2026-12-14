# Texto

```ebi-demo-open
let sample = """
First   line.
Second line with several words.
AnExtraordinarilyLongWord
""".trim()

mut mode: "normal" | "pre-wrap" | "nowrap" | "pre-line" = "normal"
mut breaking: "normal" | "anywhere" = "normal"
mut panel_width = 300pt
let heading = <Text font_size={20pt} fill="blue2" position={[0pt,-90pt]}>{mode} · {breaking}</Text>
let panel = <Box width={panel_width} height={145pt} p-16 rounded-lg bg-card_bg_dark
    white_space={mode} overflow_wrap={breaking} overflow-x-hidden
    x_align={Align.Center} y_align={Align.Center}>
    <Text font_size={18pt} text={sample} />
</Box>
panel
heading

let resize = <Animation flow="sequence">
    {animate(panel_width, to=185pt, duration=1.4s, ease="smootherstep")}
    {animate(panel_width, to=300pt, duration=1.4s, ease="smootherstep")}
</Animation>

<Animation>
    {resize.repeat(3)}
    <Animation flow="sequence">
        {wait(800ms)}
        {animate(mode, to="pre-wrap", duration=0s)}
        {wait(1.6s)}
        {animate(breaking, to="anywhere", duration=0s)}
        {wait(1.2s)}
        {animate(mode, to="nowrap", duration=0s)}
        {wait(1.3s)}
        {animate(mode, to="pre-line", duration=0s)}
        {wait(1.5s)}
        {animate(mode, to="normal", duration=0s)}
        {animate(breaking, to="normal", duration=0s)}
    </Animation>
</Animation>
```

El panel se estrecha y se ensancha continuamente a medida que cambian las reglas de ajuste de línea. Observa los espacios después de *First*, el salto de línea antes de *Second* y el punto donde se divide la palabra larga.

Las comillas triples conservan los saltos de línea y los espacios. Llama a `.trim()` para eliminar los espacios en blanco de ambos extremos de la cadena. Usa `r"""` cuando quieras que las llaves se traten como texto literal.

## Elegir una regla de ajuste de línea

`Text` comienza con `whitespace-normal`. Aplica una utilidad al texto o a su `Box` padre, o vincula `white_space={mode}` para cambiar la regla durante una animación.

| Utilidad | Espacios y tabulaciones | Saltos de línea explícitos | Se ajusta al borde de la caja |
| --- | --- | --- | --- |
| `whitespace-normal` | Colapsar | Colapsar | Sí |
| `whitespace-pre-wrap` | Conservar | Conservar | Sí |
| `whitespace-pre-line` | Colapsar | Conservar | Sí |
| `whitespace-nowrap` | Colapsar | Colapsar | No |
| `whitespace-pre` | Conservar | Conservar | No |

Usa `wrap-anywhere` o `wrap-break-word` para dividir una palabra larga que desbordaría un ancho fijo. Para recortar el desbordamiento, usa `overflow-x-hidden`. [Código](../code.md) usa `whitespace-pre` de forma predeterminada y conserva los números de línea del código fuente cuando una línea se ajusta.

## Elegir una fuente

Establece `font_size={24pt}` y `font={Font(["sans-serif"])}` para seleccionar una familia tipográfica y un tamaño.

Establece `font_weight={650}` para obtener un texto más grueso. El grosor varía de 1 a 1000 y su valor predeterminado es 400. Las fuentes variables pueden usar grosores intermedios entre sus estilos con nombre.
