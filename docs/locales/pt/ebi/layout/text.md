# Texto

`Text` renderiza tipografia multilinha estilizada que participa do [layout Box](../layout.md) e oferece suporte a edições animadas de conteúdo, trocas de fonte e cursores visíveis.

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


## Quebra de linha e espaços em branco

`Text` usa `whitespace-normal` por padrão (enquanto [Código](../code.md) usa `whitespace-pre`). Aplique um utilitário diretamente a `Text`, herde-o de um `Box` envolvente ou vincule `white_space={mode}` para alternar dinamicamente:

| Utilitário | Espaços e tabulações | Quebras de linha explícitas | Quebra na borda do Box |
| --- | --- | --- | --- |
| `whitespace-normal` | Recolher | Recolher | Sim |
| `whitespace-pre-wrap` | Manter | Manter | Sim |
| `whitespace-pre-line` | Recolher | Manter | Sim |
| `whitespace-nowrap` | Recolher | Recolher | Não |
| `whitespace-pre` | Manter | Manter | Não |

Adicione `wrap-anywhere` ou `wrap-break-word` (`overflow_wrap`) para quebrar tokens longos que excedam uma largura fixa e `overflow-x-hidden` para recortar o transbordamento horizontal.

## Fontes e pesos

- `Font(["Bricolage Grotesque", "sans-serif"])` especifica uma pilha ordenada de fallback com fontes instaladas, incluídas ou remotas do Google Fonts, ou um caminho relativo para um arquivo de fonte. `Text` usa `Font(["sans-serif"])` por padrão; [Código](../code.md) usa `Font(["monospace"])`.
- Defina `font_size={24pt}` (ou `text-sm`, `text-base`, `text-lg`, `text-xl`, `title`) e `font_weight={650}` (`1` a `1000`, padrão `400`; fontes variáveis interpolam suavemente pesos intermediários).
- Defina `fill="light1"`, `text-blue2` ou um [gradiente linear](../graphics.md#linear-gradients).

## Edição de texto e cursores

Use `.edit(...)` para substituir a string ou o `Font` de um elemento `Text` na linha do tempo e anexe valores `TextCursor` para exibir um ou mais cursores `(row, column)` baseados em 1:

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

- `"type"` preserva o prefixo compartilhado, apaga com backspace até a primeira diferença e digita os novos caracteres.
- `"morph"` desloca os caracteres sobreviventes para suas novas posições enquanto aplica fade aos caracteres adicionados e removidos.
- Chame `line.edit(font=new_font)` sem `text` para trocar fontes no local (ou vincule `font={sig_font}` quando o próprio texto for controlado por um sinal).
- Passe `cursors=[TextCursor(1, 1, shape="block", color=Color("#62a0ea66"))]` em `Text` ou [Código](../code.md) (`"bar"` marca um ponto de inserção; `"block"` cobre a célula do caractere).
