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

O painel continua estreitando e alargando conforme as regras de quebra de linha mudam. Observe os espaços após *First*, a quebra de linha antes de *Second* e onde a palavra longa é quebrada.

Aspas triplas mantêm quebras de linha e espaços. Chame `.trim()` para remover os espaços em branco de ambas as extremidades da string. Use `r"""` quando quiser que as chaves sejam tratadas como texto literal.

## Escolha uma regra de quebra de linha

`Text` começa com `whitespace-normal`. Aplique um utilitário ao texto ou ao `Box` pai, ou vincule `white_space={mode}` para alterar a regra durante uma animação.

| Utilitário | Espaços e tabulações | Quebras de linha explícitas | Quebra na borda do Box |
| --- | --- | --- | --- |
| `whitespace-normal` | Recolher | Recolher | Sim |
| `whitespace-pre-wrap` | Manter | Manter | Sim |
| `whitespace-pre-line` | Recolher | Manter | Sim |
| `whitespace-nowrap` | Recolher | Recolher | Não |
| `whitespace-pre` | Manter | Manter | Não |

Use `wrap-anywhere` ou `wrap-break-word` para quebrar uma palavra longa que ultrapassaria uma largura fixa. Para recortar o excesso, use `overflow-x-hidden`. [Código](../code.md) usa `whitespace-pre` por padrão e mantém os números de linha de origem quando uma linha é quebrada.

## Escolha uma fonte

Defina `font_size={24pt}` e `font={Font(["sans-serif"])}` para selecionar uma família e um tamanho de fonte.

Defina `font_weight={650}` para um texto mais espesso. O peso varia de 1 a 1000 e o padrão é 400. Fontes variáveis podem usar pesos entre seus estilos nomeados.
