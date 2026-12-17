# Variáveis

```ebi-demo-open
mut level = 0.25
let track_width = 252pt
sig bar_width = track_width * level
sig diameter = 32pt + 88pt * level
sig angle = 180deg * level

<Box flex-col items-center gap-12 x_align={Align.Center} y_align={Align.Center}>
    <Box width={track_width} h-120>
        <Box absolute width={diameter} height={diameter} rounded-full bg-green3
            position={[-25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
        <Box absolute w-84 h-54 rounded-6 bg-orange2 rotation={angle}
            position={[25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
    </Box>
    <Text font_size={36pt} font_weight={650} fill="light1">{level:.0%}</Text>
    <Box width={track_width} h-8 rounded-full bg-dark3>
        <Box absolute width={bar_width} h-full rounded-full bg-blue3
            x_align={Align.Start} y_align={Align.Center} />
    </Box>
</Box>

animate(level, to=0.9, duration=1.4s, ease="smootherstep")
animate(level, to=0.25, duration=1.4s, ease="smootherstep")
```


## Vinculações e reatividade

O Ebi tem três formas de vinculação:

- `let` captura um instantâneo imutável de um valor como ele está agora.
- `mut` cria uma entrada mutável que você pode reatribuir ou controlar com
  `animate(...)`.
- `sig` define um sinal reativo derivado de outras entradas que é atualizado
  automaticamente sempre que essas entradas mudam.

Nomes padrão são protegidos, e sombrear (*shadowing*) uma vinculação envolvente
é um erro.

Atributos de elementos mantêm expressões ao vivo. Use `let saved = level` quando
precisar de um instantâneo em vez de uma dependência ao vivo. Expressões de
sinal devem ser puras, e duas animações não podem escrever na mesma entrada
`mut` ao mesmo tempo.

Para passar e retornar sinais ao vivo em funções, consulte
[Parâmetros e retornos de sinal](functions.md#signal-parameters-and-returns).
Para animação de sinal por quadros-chave, consulte [Curvas](types/curves.md).

## Entradas refletidas

`reflect(default, key=..., label=...)` expõe uma entrada tipada em tempo de
execução no escopo do módulo para que os valores possam ser ajustados no
inspetor do Shrimply, no playground do navegador ou na
[CLI](cli.md#reflected-input-overrides):

```ebi-demo
let title = reflect("Opening titles")
let accent = reflect(Color("blue3"), key="palette.accent", label="Accent Color")
let max_lines: Option<Number> = reflect(None)
let opacity: Percent<0%, 100%, 5%> = reflect(50%)
let style = { fill=reflect(Color("light1")), radius=reflect(12pt) }
{title=title, colors=[accent, style.fill], max_lines=max_lines, opacity=opacity, style=style}
```


### Tipos numéricos e de unidade limitados

`Percent<0%, 100%, 5%>` declara um mínimo inclusivo, um máximo inclusivo e o
passo do controle no inspetor, nessa ordem. Todos os três argumentos usam a
unidade do tipo base — por exemplo, `Number<0.25, 3, 0.05>` para velocidade de
reprodução ou `Duration<0s, 2s, 50ms>` para um atraso. Um valor explícito como
`53%` ainda é válido dentro dos limites, e o Ebi verifica os limites tanto nos
padrões quanto nas substituições.

Nomeie qualquer um dos argumentos para defini-los de forma independente. Por
exemplo, `Length<step=1pt>` mantém o comprimento sem limites e dá ao controle no
inspetor um incremento de 1 pt. `Length<12pt, step=1pt>` também define um
mínimo. Limites e incrementos omitidos usam as configurações do tipo base.

### Regras de reflexão

- As chaves padrão são `relative/file.ebi::variable_name` (além de caminhos de
  campos aninhados como `style.fill`). Defina uma `key="..."` explícita para
  manter as substituições salvas estáveis entre renomeações de variáveis; chaves
  duplicadas falham.
- `reflect` deve ser executado uma única vez no escopo do módulo, fora de funções auxiliares, laços e desvios. Em uma declaração `sig`, ele deve ser todo o inicializador; coloque os cálculos em um sinal separado.

### Compartilhar valores entre clipes

No Shrimply, `let gain = reflect(100)` fornece ao clipe uma constante editável. Use `sig level = reflect(0.25)` quando a entrada também precisar aceitar uma conexão. O padrão fornece o valor local até que você o substitua ou conecte uma fonte.

Prefixe um `let` ou `sig` de nível superior com `export` para oferecer seu valor a outros clipes. Por exemplo, esta cena exporta um número variável e uma cor editável.

```ebi
export let accent = reflect(Color("red"))
mut progress = 0
export sig wave = progress * 0.5
<Box w-100 h-100 fill={accent} opacity={wave}/>
animate(progress, to=1, duration=2s)
```

No inspetor **Signals** do clipe receptor, selecione uma exportação compatível no menu **source** da entrada. O menu lista cenas e [expressões de propriedades](expressions.md) na mesma sequência e exclui conexões que criariam um ciclo. O Shrimply amostra a fonte no tempo atual da sequência usando o próprio relógio do clipe de origem. Escolha **Local** para desconectar e recuperar o valor local. Uma exportação ausente aparece como **Unavailable** até que você desconecte ou escolha uma substituição.
