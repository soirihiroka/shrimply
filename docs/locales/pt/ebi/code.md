# Código

```ebi-demo-open
type PreviewEdit = "type" | "morph"
let effect: PreviewEdit = "type"
let pattern = r"0[0-9]"
let replacement = "04"
mut row = 1
mut column = 1
mut cursor_shape: "block" | "bar" = "block"
sig cursors: List<TextCursor> = [TextCursor(row, column, shape=cursor_shape)]
fn highlight(radius: Length): CodeTheme {
    return CodeTheme(selection=Color("#3584e470"), inactive_opacity=0.65, selection_radius=radius)
}

let view = <Code lang="python" width={84%} h-134 font_size={13pt} line_height={18pt}
    theme={highlight(0pt)} cursors={cursors} line_numbers={true} scope_indicators={true}
    position={[0pt, -14pt]} x_align={Align.Center} y_align={Align.Center}>
    def summarize(items):
        total = sum(items)
        return f"{total:02}"

    def report(items):
        label = summarize(items)
        return f"Total: {label}"
</Code>
let command_hint = <Text font={Font(["monospace"])} font_size={14pt} fill="blue2"
    position={[0pt, 81pt]} x_align={Align.Center} y_align={Align.Center}>NORMAL</Text>
view
command_hint
wait(450ms)
command_hint.edit("3Gf0v")
row = 3
column = 21
view.range(regex="0", within=view.range(name="summarize")).select(duration=250ms, ease="smooth")
wait(350ms)
command_hint.edit("l")
column = 22
view.range(regex=pattern).select(duration=250ms, ease="smooth")
view.style(theme=highlight(2pt), duration=500ms, ease="smooth")
wait(400ms)
command_hint.edit("<Esc>")
view.select(duration=200ms)
command_hint.edit(":%s/" + pattern + "/" + replacement + "/")
view.range(regex=pattern).select(duration=250ms, ease="smooth")
wait(650ms)
cursor_shape = "bar"
view.range(regex=pattern).edit(code=replacement, duration=750ms, animation=effect)
wait(400ms)
cursor_shape = "block"
command_hint.edit("ggzc")
row = 1
column = 1
view.range(name="summarize").fold(duration=150ms, ease="smooth")
wait(650ms)
command_hint.edit("zo")
view.range(name="summarize").unfold(duration=150ms, ease="smooth")
wait(900ms)
```

A pré-visualização segue uma sequência de edição do Vim. `v` inicia uma seleção por caractere,
`l` a estende, `:%s` substitui a correspondência da expressão regular e `zc` e `zo` fecham e abrem a
dobra `summarize`. Altere `replacement` ou experimente `effect = "morph"` no código-fonte.

Dê ao código-fonte embutido um atributo `lang` e passe-o como `code={source}` ou como um corpo XML
literal. Use `src="file.py"` para carregar um arquivo relativo à origem da cena.
Dimensões fixas permitem [rolar](elements/box.md#scrolling) ou [quebrar linhas longas](elements/text.md).

Um `Code` usa fonte monoespaçada por padrão. `Text` usa sans-serif por padrão.

Ambos aceitam uma lista de cursores. Linhas e colunas começam em 1. Um cursor `"bar"`
marca um ponto de inserção. Um cursor `"block"` cobre o próximo caractere por
padrão. Defina `color`, `width` ou `radius` para personalizar qualquer uma das formas.

```ebi
<Text cursors={[
    TextCursor(1, 1, shape="block", color=Color("#62a0ea66")),
    TextCursor(1, 6, width=2pt, radius=1pt),
]}>Ready</Text>
```

## Aplicar patches e editar

`CodeStyle`, `CodeTheme` e `CodeSpan` nomeiam os registros retornados por seus
construtores de mesmo nome. `Text.edit` e `Code.edit` têm `0s` como padrão.
Dobrar e desdobrar têm `100ms` como padrão. Outros métodos temporizados têm `300ms` como padrão.
Defina `ease` para alterar o ritmo de uma
edição temporizada. O padrão é `"spring"`.

```ebi-signature
view.edit(text?: String, font?: Font, animation: EditAnimation = "morph"): Animation
code.patch(patch?: String, src?: String, animation: EditAnimation = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: EditAnimation = "morph",
               file?: String): Animation
```

Use `edit(text, font=...)` em um `Text` ou `Code` para substituir seu
conteúdo na linha do tempo. Use `edit(font=...)` para alterar a fonte e manter o
texto atual. Para texto controlado por um sinal, vincule a fonte a um sinal para alterá-la
ao longo do tempo. Um `Code` destaca a substituição em sua linguagem
atual. Use `selection.edit(code=...)` para substituir um intervalo de código-fonte ou passe uma
string de diff unificado para `code.patch(patch=...)`. Qualquer um dos métodos aceita um
arquivo de substituição ou de patch por meio de `src=...` no lugar do conteúdo embutido.
Especifique `file` quando o diff contiver alterações para vários arquivos.

* `type` mantém o prefixo compartilhado de um trecho alterado, apaga com backspace até a primeira diferença e então digita a substituição.
* `morph` move o texto sobrevivente e aplica fade aos caracteres que entram ou saem.

`EditAnimation` é `"type" | "morph"`. Métodos temporizados aceitam um `Easing` como `"linear"` ou `"smooth"`.

## Selecionar um intervalo

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` precisa de um seletor e de uma correspondência única. `ranges` retorna todas as correspondências,
possivelmente vazio; `occurrence` só está disponível em `range`.

| Seletor | Significado |
| --- | --- |
| `name="WorkQueue.push"` | Nome de declaração qualificado; um nome simples único também funciona. |
| `level=2` | Profundidade sintática. |
| `line=24, end_line=28` | Intervalo de linhas do código-fonte. |
| `line=24, column=8, length=5` | Texto dentro de uma linha do código-fonte. |
| `character=120, length=8` | Texto em um deslocamento global de caracteres. |
| `regex="return [0-9]+", occurrence=2` | Uma correspondência de regex; use strings raw para chaves em regex. |
| `within=code.range(name="WorkQueue")` | Restringe outro seletor a este intervalo. |

Linhas, colunas, caracteres e ocorrências começam em 1. O seletor `end_line`
inclui essa linha; os pontos finais de `CodeRange` retornados são exclusivos.
Intervalos vinculados pertencem a uma visualização/revisão. Consulte novamente após um patch; cadeias
embutidas são resolvidas quando sua animação é posicionada.

## Dobrar e estilizar

```ebi-demo-open
let alternate: "fade" | "morph" = "fade"
let view = <Code lang="python" width={86%} h-114 font_size={12pt}
    line_numbers={true} scope_indicators={true}
    x_align={Align.Center} y_align={Align.Center}>
    def total(x, y):
        result = x + y
        return result

    print(total(2, 3))
</Code>
let scope = view.range(name="total")
view
wait(500ms)
scope.fold(duration=300ms, ease="linear")
wait(400ms)
scope.unfold(duration=300ms, ease="linear")
wait(500ms)
scope.fold(animation=alternate, duration=300ms, ease="linear")
wait(400ms)
scope.unfold(animation=alternate, duration=300ms, ease="linear")
wait(500ms)
```

A primeira dobra e desdobra usam `"collapse"` e `"expand"` por padrão. A altura
visível do corpo muda à medida que as linhas abaixo se movem. O segundo par usa `"fade"`
para fazer transição cruzada entre os layouts. Experimente `alternate = "morph"` para mover o texto sobrevivente e
aplicar fade às partes alteradas.

```ebi-signature
selection.fold(animation: "collapse" | "morph" | "fade" = "collapse"): Animation
selection.unfold(animation: "expand" | "morph" | "fade" = "expand"): Animation
selection.select(): Animation
selection.scroll_to(align: "nearest" | "start" | "center" | "end" = "nearest"): Animation
selection.style(style: CodeStyle): Animation
code.select(ranges?: List<CodeRange>): Animation
code.style(spans?: List<CodeSpan>, theme?: CodeTheme,
           line_numbers?: Bool, scope_indicators?: Bool): Animation
```

As dobras afetam um escopo de forma independente. Uma seleção por linha ou regex escolhe seu
escopo continente mais interno. As mesmas opções de animação funcionam com
`code.fold(range=selection)` e `code.unfold(range=selection)`.

`CodeStyle` aceita fill, background, opacity, bold, italic, underline e
strike; `CodeTheme` aplica regras de captura nomeadas e `CodeSpan` sobrescreve
intervalos explícitos de código-fonte. Spans posteriores prevalecem. `code.select()` limpa a seleção;
`code.style(spans=[])` limpa as sobrescritas de span.

Defina `selection` em `CodeTheme` para controlar a cor e o alfa do destaque,
e `selection_radius` para controlar o raio dos cantos. Use
`code.style(theme=..., duration=...)` para animar qualquer uma das alterações enquanto um intervalo
estiver selecionado. Defina `inactive_opacity=1` para manter o código ao redor com opacidade total.

Números de linha e indicadores de escopo ficam ocultos por padrão. Anime-os com
`code.style(line_numbers=true, scope_indicators=true)`. As setas de escopo giram
com a dobra. Uma propriedade controlada por sinal deve ser alterada por meio de sua entrada,
em vez de um segundo gravador de estilo/patch.

Linguagens incluídas: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON,
Bash, TOML, YAML, SQL e texto simples. Código exibido inválido permanece visível
com diagnósticos de sintaxe.
