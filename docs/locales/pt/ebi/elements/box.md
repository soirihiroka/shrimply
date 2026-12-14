# Box e layout

```ebi-demo-open
fn tiles(): List<Element> {
    return [
        <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-purple3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-orange3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-green3/>,
    ]
}

let row_count = 4
let label_height = 15pt
let section_gap = 5pt

fn caption(label: String): Element {
    return <Text text-sm height={label_height} fill="light1">{label}</Text>
}

mut compression = 0
sig row_width = 100% - 42% * compression
sig row_height = 32pt - 6pt * compression
sig column_width = 100% - 18% * compression
sig column_height = row_count * row_height + (row_count - 1) * (label_height + 2 * section_gap)

<Box w-94% h-244 p-10 gap-12 flex-row items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Box w-70% shrink-0 flex-col gap={section_gap}>
        {caption("Fixed gap")}
        <Box width={row_width} height={row_height} p-6 flex-row gap-10 items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space between")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-between items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space around")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-around items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Row growth")}
        <Box width={row_width} height={row_height} p-6 gap-10 flex-row rounded-8 bg-dark3>
            <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>
            <Box basis-48 grow h-full rounded-5 bg-purple3/>
            <Box basis-52 flex_grow={2} h-full rounded-5 bg-orange3/>
            <Box w-26 h-full shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
    <Box grow flex-col gap={section_gap}>
        {caption("Column growth")}
        <Box width={column_width} height={column_height} p-6 gap-6 flex-col items-center rounded-8 bg-dark3>
            <Box w-26 h-18 shrink-0 rounded-5 bg-blue3/>
            <Box w-26 basis-60 grow rounded-5 bg-purple3/>
            <Box w-26 basis-60 flex_grow={2} rounded-5 bg-orange3/>
            <Box w-26 h-18 shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
</Box>

wait(450ms)
animate(compression, to=1, duration=1100ms, ease="smootherstep")
wait(450ms)
animate(compression, to=0, duration=1100ms, ease="smootherstep")
```

À medida que as caixas são redimensionadas, `gap-10` mantém os blocos da primeira linha separados por 10 pontos.
`justify-between` coloca o espaço disponível entre os blocos. Com
`justify-around`, os espaços externos têm metade da largura dos espaços entre os blocos.

Nos exemplos de crescimento, os blocos azul e verde mantêm o tamanho no eixo principal com
`shrink-0`. Os blocos roxo e laranja partem de seus tamanhos `basis-*` e
encolhem quando falta espaço. Quando há espaço para crescer, o laranja ocupa o dobro de
espaço extra em comparação ao roxo. Isso altera as larguras na linha e as alturas na coluna.

Use [Animação](../animation.md) para organizar quando as ações são reproduzidas. Seu espaçamento e preenchimento usam durações.

## Organizar filhos

Um `Box` é transparente por padrão e empilha seus filhos verticalmente. Um `Box` simples preenche a largura disponível e assume a altura de seus filhos. Use `flex-row` para fluxo horizontal ou `flex-col` para fluxo flex vertical. Uma caixa flex sem largura definida ajusta-se ao seu conteúdo dentro da largura disponível. Adicione `w-full` para preencher esse espaço.

| Atributos úteis | Efeito |
| --- | --- |
| `gap-8`, `p-16` | Adicionam espaço entre os filhos ou ao redor do conteúdo. |
| `items-start`, `items-center`, `items-end` | Alinham os filhos transversalmente ao fluxo. |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Distribuem os filhos ao longo do fluxo. |
| `grow`, `shrink`, `basis-80` | Controlam como um filho usa o espaço disponível. |
| `flex-wrap` | Iniciam uma nova linha ou coluna quando os filhos ficam sem espaço. |

## Dimensionar e posicionar elementos

```ebi-demo-open
fn tile(width: Length, color: Color): Element {
    return <Box width={width} h-26 shrink-0 rounded-5 fill={color}/>
}

mut wrap_width = 100%

<Box w-94% p-12 gap-7 flex-col items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Text text-sm fill="light1">Fixed, growing, and percentage widths</Text>
    <Box w-full h-42 p-6 gap-6 flex-row rounded-8 bg-dark3>
        <Box w-66 h-full shrink-0 rounded-5 bg-blue4 flex-row items-center justify-center>
            <Text text-sm fill="light1">66pt</Text>
        </Box>
        <Box basis-48 grow h-full rounded-5 bg-purple4 flex-row items-center justify-center>
            <Text text-sm fill="light1">Grow</Text>
        </Box>
        <Box w-28% h-full rounded-5 bg-green5 flex-row items-center justify-center>
            <Text text-sm fill="light1">28%</Text>
        </Box>
    </Box>
    <Text text-sm fill="light1">Wrapping fixed-width tiles</Text>
    <Box width={wrap_width} p-6 gap-6 flex-row flex-wrap rounded-8 bg-dark3>
        {tile(50pt, Color("blue3"))}
        {tile(66pt, Color("purple3"))}
        {tile(42pt, Color("orange3"))}
        {tile(58pt, Color("green3"))}
        {tile(46pt, Color("red3"))}
        {tile(62pt, Color("yellow3"))}
    </Box>
</Box>

wait(600ms)
animate(wrap_width, to=55%, duration=900ms, ease="smootherstep")
wait(600ms)
animate(wrap_width, to=100%, duration=900ms, ease="smootherstep")
```

O primeiro bloco mantém sua largura de 66 pontos. O segundo parte de uma base de 48 pontos e cresce para ocupar o espaço livre. O terceiro começa com 28% da largura de conteúdo da linha. Na segunda linha, `flex-wrap` move os blocos para novas linhas conforme o contêiner se estreita.

Use `w-240` ou `h-100` para definir um tamanho em pontos. Assim como no Tailwind, `w-full` é uma abreviação para `width={100%}`. Ele usa a largura de conteúdo do elemento pai após o preenchimento, ou a largura da tela para um elemento de nível superior. Em uma linha flex, ele pode encolher para dividir espaço com os irmãos. Use `shrink-0` quando o item precisar manter sua largura total.

Use `width={60%}` para outras porcentagens ou `h-full` para preencher uma altura definida do elemento pai. Atributos explícitos sobrescrevem os utilitários.

Use `x_align={Align.Center}` ou `y_align={Align.End}` para alinhar o próprio elemento. `position={[x, y]}` o desloca. Um filho com `absolute` pode sobrepor irmãos sem ocupar espaço no fluxo. Para uma caixa recortada e rolável, consulte [Rolagem](#scrolling).

## Materiais de superfície

Um `Box` aceita um `material` junto com seus atributos usuais de layout.
`corner_style="continuous"` suaviza a transição de cada borda reta
para o canto.

```ebi-demo-open
fn<sig> sheen(ctx: ShaderContext, sig sweep: Number, shade: Color, shine: Color): Color {
    let light = max(0, 1 - 4 * abs(ctx.u - 0.45 * ctx.v - sweep))
    return Rgb(
        lerp(shade.to_rgb().red, shine.to_rgb().red, light),
        lerp(shade.to_rgb().green, shine.to_rgb().green, light),
        lerp(shade.to_rgb().blue, shine.to_rgb().blue, light),
    )
}

mut progress = 0.12
sig sweep = -0.42 + 1.46 * progress
let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("yellow1").alpha(24%))
let press_example = <Box w-full h-108 rounded-18 corner_style="continuous" fill="purple5"/>
let highlight = sheen(sweep = sweep, shade = Color("dark4"), shine = Color("blue1"))

<Box w-full h-full p-14 gap-10 flex-row items-center fill="dark4">
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Glass</Text>
        <Box w-full h-108 rounded-14 flex-row items-center justify-center fill="dark3" overflow="hidden">
            <Box absolute w-full h-full p-6 gap-5 flex-row>
                <Box flex-1 h-full rounded-3 fill="orange1"/>
                <Box flex-1 h-full rounded-3 fill="blue2"/>
                <Box flex-1 h-full rounded-3 fill="green1"/>
                <Box flex-1 h-full rounded-3 fill="purple2"/>
                <Box flex-1 h-full rounded-3 fill="yellow1"/>
            </Box>
            <Box w-76% h-66% rounded-18 corner_style="continuous" material={glass}/>
        </Box>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Press ripple</Text>
        {press_example}
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader = highlight)}/>
    </Box>
</Box>

<Animation flow="parallel">
    {press_example.ripple(tint = Color("purple1").alpha(85%), origin = [0.27, 0.58], grain = 0.65)}
    {animate(progress, to = 1, duration = 1.8s, ease = "linear")}
</Animation>
wait(350ms)
```

- `Material.glass` amostra os desenhos anteriores na mesma camada. Ele refrata
  e desfoca o plano de fundo. A borda iluminada e o chanfro mais escuro respondem ao
  brilho do fundo tingido. Defina `blur` como o desvio padrão gaussiano
  em pontos e `refraction` como a distorção máxima em pontos.
  Altere o alfa da tonalidade para ajustar sua intensidade.
- `Material.shader` executa uma função de GPU diretamente na superfície da caixa.
  Um argumento `sig` vinculado atualiza o shader conforme o sinal muda.
  Consulte [funções de GPU](../functions.md#gpu-functions) para ver os campos de `ShaderContext`.

### Papel

`Material.paper` exibe fibras finas e um ruído de gradiente sutil em uma folha
lisa. Defina `color` para o tom base da folha, `grain` de 0 a 1 para a
intensidade da textura e `scale` de 0,01 a 100 para dimensionar a textura. O
acabamento se move e gira junto com a caixa.

Defina `seed` como um número inteiro para obter um padrão repetível. Valores fracionários de `seed`
mesclam padrões vizinhos. O papel azul abaixo anima `seed` de 0
a 2 e vice-versa.

```ebi-demo-open
let white = Material.paper()
let blue = Color("blue1")
mut seed = 0
sig blue_paper = Material.paper(color = blue, seed = seed)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Paper</Text>
        <Box w-full h-144 rounded-4 material={white}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Blue paper</Text>
        <Box w-full h-144 rounded-4 material={blue_paper}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-144 rounded-4 material={Material.eggshell(color = blue)}/>
    </Box>
</Box>

animate(seed, to = 2, duration = 3s, ease = "linear")
animate(seed, to = 0, duration = 3s, ease = "linear")
```

### Casca de ovo

`Material.eggshell` confere à superfície um acabamento fino e granuloso com variação
tonal suave sob os grãos. A amostra à direita usa o mesmo azul do
papel ao lado dela. O acabamento casca de ovo aceita os mesmos controles `color`, `grain` e `scale`.

### Mármore

`Material.marble` desenha pedra com veios suaves. `color` e `vein` usam por padrão
`light1` e `light5` do Adwaita. `contrast` define a intensidade dos veios de 0 a 1 e
tem valor padrão 0,35. `scale` define o tamanho do padrão de 0,01 a 100, com
valores maiores resultando em espaçamento mais amplo. Os veios permanecem fixos à caixa conforme ela se
move ou gira.

```ebi-demo-open
let cool = Material.marble(color = Color("blue1"), vein = Color("blue5"), contrast = 0.65)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-128 rounded-8 material={Material.marble()}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Blue marble</Text>
        <Box w-full h-128 rounded-8 material={cool}/>
    </Box>
</Box>
```

### Hachuras

`Material.hatches` desenha conjuntos sobrepostos de traços finos de tinta sobre o
preenchimento da caixa. O padrão coloca 50 traços a cada 100 pontos, cada um com 0,45 ponto
de largura, em direções variadas em torno de `45deg`. Altere `density` para ajustar
o espaçamento, `width` para ajustar a espessura e `length` para dimensionar os
conjuntos. `roughness` varia as direções dos traços de 0 a 1. Defina
`crosshatch = false` para um único conjunto de direções.

```ebi-demo-open
let ink = Color("dark4").alpha(72%)
<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-128 rounded-8 fill="light2" material={Material.hatches(color = ink)}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">One main angle</Text>
        <Box w-full h-128 rounded-8 fill="light2"
            material={Material.hatches(color = ink, crosshatch = false)}/>
    </Box>
</Box>
```

## Efeitos de ondulação

`box.ripple()` reproduz uma onda transitória de toque sobre uma caixa. Ela começa em
`origin`, que por padrão é o centro. Use `[0, 0]` para o canto superior esquerdo
ou `[1, 1]` para o inferior direito. Defina `tint` para alterar a cor e
`grain=0` para remover os brilhos das bordas.

O padrão dura `825ms` com a curva `fast_out_slow_in` do Android ao pressionar
e liberação linear. Defina `duration` para escalar ambas as fases ou forneça
`ease` para controlar a onda durante todo o efeito. A curva de suavização pode ser um
nome como `"linear"` ou uma [Curva](../types/curves.md) escalar que mapeia
o tempo normalizado para o progresso da onda de 0 a 1.

## Rolagem

Defina `overflow` (ou `overflow_x` e `overflow_y`) em um `Box` para recortar os filhos
e animar a posição de rolagem:

- `"auto"` — exibe uma barra de rolagem quando o conteúdo transborda
- `"scroll"` — exibe sempre uma barra de rolagem
- `"hidden"` — recorta o conteúdo e rola programaticamente
- `"visible"` — permite que os filhos ultrapassem os limites da caixa (ambos os eixos devem ser `"visible"`)

```ebi-demo-open
fn Row(label: String, color: String): Element {
    return <Box shrink-0 p-12 rounded-lg fill={Color(color)}>
        <Text text-lg>{label}</Text>
    </Box>
}

let viewport = <Box w-54% h-52% flex-col p-10 gap-8 rounded-xl bg-card_bg_dark
    overflow-y-auto x_align={Align.Center} y_align={Align.Center}>
    {Row("01 · Start", "blue4")}
    {Row("02 · Keep going", "purple4")}
    {Row("03 · Almost there", "green5")}
    {Row("04 · End", "orange5")}
</Box>
viewport
wait(400ms)
viewport.scroll_to(y=100%, duration=1.3s, ease="smootherstep")
wait(400ms)
viewport.scroll_to(y=0%, duration=1.3s, ease="smootherstep")
```

```ebi-signature
view.scroll_to(
    to?: List<Length, 2> | List<Percent, 2>,
    x?: Length | Percent, y?: Length | Percent,
    line?: Number, range?: CodeRange,
    align: "nearest" | "start" | "center" | "end" = "nearest",
    duration: Duration = 300ms, ease: Easing = "spring"
): Animation
```

Use `to` para ambos os eixos, `x` ou `y` para um único eixo, ou `line` / `range` com
[Code](../code.md) (a numeração de linhas começa em 1). Defina `scroll={offset}` em
múltiplas visualizações e anime `offset` com `animate(...)` para rolá-las em sincronia.
