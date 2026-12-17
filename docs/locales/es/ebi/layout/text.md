# Texto

`Text` renderiza tipografía multilínea con estilo que participa en la [disposición de Box](../layout.md) y admite ediciones animadas de contenido, cambios de fuente y cursores visibles.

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


## Ajuste de línea y espacios en blanco

`Text` usa `whitespace-normal` de forma predeterminada (mientras que [Código](../code.md) usa `whitespace-pre`). Aplica una utilidad directamente a `Text`, herédala de un `Box` contenedor o vincula `white_space={mode}` para cambiarla dinámicamente:

| Utilidad | Espacios y tabulaciones | Saltos de línea explícitos | Se ajusta al borde de la caja |
| --- | --- | --- | --- |
| `whitespace-normal` | Colapsar | Colapsar | Sí |
| `whitespace-pre-wrap` | Conservar | Conservar | Sí |
| `whitespace-pre-line` | Colapsar | Conservar | Sí |
| `whitespace-nowrap` | Colapsar | Colapsar | No |
| `whitespace-pre` | Conservar | Conservar | No |

Añade `wrap-anywhere` o `wrap-break-word` (`overflow_wrap`) para dividir tokens largos que excedan un ancho fijo, y `overflow-x-hidden` para recortar el desbordamiento horizontal.

## Fuentes y pesos

- `Font(["Bricolage Grotesque", "sans-serif"])` especifica una pila ordenada de reserva con fuentes instaladas, incluidas o remotas de Google Fonts, o una ruta relativa a un archivo de fuente. `Text` usa `Font(["sans-serif"])` por defecto; [Código](../code.md) usa `Font(["monospace"])`.
- Define `font_size={24pt}` (o `text-sm`, `text-base`, `text-lg`, `text-xl`, `title`) y `font_weight={650}` (de `1` a `1000`, `400` por defecto; las fuentes variables interpolan suavemente los pesos intermedios).
- Define `fill="light1"`, `text-blue2` o un [degradado lineal](../graphics.md#linear-gradients).

## Edición de texto y cursores

Usa `.edit(...)` para reemplazar la cadena o el `Font` de un elemento `Text` en la línea de tiempo, y adjunta valores `TextCursor` para mostrar uno o más cursores `(row, column)` basados en 1:

```ebi-demo-open
let line = <Text font_size={28pt} font_weight={650} fill="light1"
    x_align={Align.Center} y_align={Align.Center}>Draft cut</Text>
line
wait(450ms)
line.edit("Draft timeline", animation="type", duration=650ms)
wait(450ms)
line.edit("Final timeline", animation="morph", duration=650ms)
wait(500ms)
```

```ebi-signature
text.edit(
    text?: String,
    font?: Font,
    animation: "morph" | "type" = "morph",
    duration: Duration = 0s,
    ease: Easing = "spring"
): Animation

TextCursor(
    row: Number,
    column: Number,
    shape: "bar" | "block" = "bar",
    color?: Color,
    width?: Length,
    radius?: Length
): TextCursor
```

- `"type"` conserva el prefijo compartido, borra hacia atrás hasta la primera diferencia y escribe los caracteres nuevos.
- `"morph"` desplaza los caracteres que permanecen a sus nuevas posiciones mientras desvanece los caracteres añadidos y eliminados.
- Llama a `line.edit(font=new_font)` sin `text` para cambiar de fuente en el sitio (o vincula `font={sig_font}` cuando el propio texto depende de una señal).
- Pasa `cursors=[TextCursor(1, 1, shape="block", color=Color("#62a0ea66"))]` en `Text` o en [Código](../code.md) (`"bar"` marca un punto de inserción; `"block"` cubre la celda del carácter).
