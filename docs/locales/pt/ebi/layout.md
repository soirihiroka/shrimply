# Layout

`Box` é o contêiner de layout de uso geral e retângulo arredondado do Ebi. Ele organiza os elementos filhos com fluxo flexbox, recorta e rola o conteúdo excedente e compartilha utilitários de tipografia, transbordamento e dimensionamento com [Texto e fontes](layout/text.md), [Código](code.md) e [Matemática (TeX)](layout/tex.md).

Para acabamentos de superfície (`Material.*`) e efeitos de pixel em GPU (`Effect`) em caixas, consulte [Materiais e efeitos](graphics/materials-and-effects.md). Para distribuir ações no tempo usando o mesmo modelo de fluxo, consulte [Animação](animation.md).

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


## Organizar filhos

Um `Box` simples é transparente, preenche a largura disponível e empilha seus filhos verticalmente. Adicionar `flex-row` (ou `flex`) alterna para o fluxo flex horizontal, e `flex-col` alterna para o fluxo flex vertical. Um contêiner flex sem largura explícita encolhe para se ajustar ao conteúdo; adicione `w-full` quando ele precisar ocupar toda a largura do pai.

| Utilitário ou atributo | Efeito |
| --- | --- |
| `flex-row` (`flex`), `flex-col` | Direção flex horizontal ou vertical (`flex_direction`). |
| `gap-8`, `p-16` | Espaço entre filhos (`gap`) ou interno à caixa (`padding`). |
| `items-start`, `items-center`, `items-end` | Alinhamento no eixo transversal (`align={Align.Center}`). |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Distribuição no eixo principal (`justify={Justify.SpaceBetween}`). |
| `grow`, `grow-0`, `shrink`, `shrink-0`, `basis-80`, `flex-1`, `flex-none` | Crescimento, encolhimento e tamanho inicial no eixo principal (`flex_grow`, `flex_shrink`, `flex_basis`). |
| `flex-wrap` | Quebra os filhos em linhas adicionais quando o espaço acaba (`wrap=true`). |

## Tamanho, alinhamento e posição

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

- `w-240` e `h-100` definem tamanhos em pontos. `w-full` e `h-full` expandem para `100%` da área de conteúdo do pai (ou da tela no nível superior); adicione `shrink-0` em uma linha flex para evitar encolhimento. Utilitários percentuais como `w-28%` também funcionam diretamente nas tags.
- `x_align={Align.Center}` e `y_align={Align.End}` ancoram um elemento dentro do seu espaço, e `position={[x, y]}` o desloca por comprimentos ou porcentagens.
- `absolute` (`position_mode="absolute"`) sobrepõe um elemento sem reservar espaço no fluxo do pai (`relative` é o padrão).
- Chame `bg(Color("dark5"))` (inclusive com uma cor reativa `sig`) para definir a cor de fundo da cena; use `bg(Color("transparent"))` para composição transparente sobre faixas inferiores no Shrimply.

## Utilitários de estilo

As tags XML aceitam atributos utilitários concisos que são traduzidos diretamente para parâmetros tipados do elemento. Atributos explícitos `name={value}` sempre sobrescrevem os padrões dos utilitários.

| Categoria | Utilitários | Expande para |
| --- | --- | --- |
| Predefinições de superfície | `card`, `raised`, `pill`, `suggested`, `destructive` | `radius`, `fill` e `padding` pré-configurados (`card` = 12pt de raio/preenchimento em `card_bg_dark`; `pill` = raio completo + 8pt de preenchimento). |
| Raio de canto | `rounded-none`, `rounded-sm` (4pt), `rounded` (8pt), `rounded-lg` (12pt), `rounded-xl` (18pt), `rounded-full`, `rounded-N` | `radius` em pontos (ou `"full"`). Combine com `corner_style="continuous"` em `Box` para cantos squircle. |
| Preenchimento e gradientes | `bg-COLOR`, `bg-linear-to-{t,tr,r,br,b,bl,l,tl}` + `from-*` / `via-*` / `to-*` | `fill` sólido ou `LinearGradient`; consulte [Cores e gradientes](graphics.md#linear-gradients). |
| Bordas | `border` (1pt), `border-N`, `border-COLOR` | `border_width` em pontos e `border_color`. |
| Tamanho e espaçamento | `w-N`, `w-N%`, `w-full`, `h-N`, `h-N%`, `h-full`, `basis-N`, `p-N`, `gap-N` | `width`, `height`, `flex_basis`, `padding` e `gap`. |
| Tipografia | `text-sm` (12pt), `text-base` (16pt), `text-lg` (20pt), `text-xl` (24pt), `title` (32pt), `text-COLOR` | `font_size` e `fill` do texto; consulte [Texto e fontes](layout/text.md). |
| Quebra de linha e transbordamento | `whitespace-*`, `wrap-*`, `overflow-*`, `overflow-x-*`, `overflow-y-*` | Regras de quebra de texto e recorte de rolagem. |

## Transbordamento e rolagem

Defina `overflow` (ou `overflow_x` e `overflow_y`) em um `Box` para recortar filhos e animar deslocamentos de rolagem:

- `"auto"`: exibe uma barra de rolagem quando o conteúdo transborda
- `"scroll"`: exibe sempre uma barra de rolagem
- `"hidden"`: recorta o conteúdo e rola programaticamente sem barra de rolagem
- `"visible"`: permite que os filhos ultrapassem a caixa (ambos os eixos devem ser `"visible"`)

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

Passe `to` para ambos os eixos, `x` ou `y` para um único eixo, ou `line` / `range` em um bloco [Código](code.md) (números de linha baseados em 1). Vincule `scroll={offset}` em várias visualizações e anime `offset` com `animate(...)` para rolá-las em sincronia.

## Anexos e consultas de layout

Use `Attach` para manter uma legenda, selo ou rótulo ancorado a outro elemento enquanto ele se move, muda de tamanho ou gira:

```ebi-signature
Attach(
    target: Element,
    child: Element,
    at: List<Percent, 2> = [50%, 50%],
    origin: List<Percent, 2> = [50%, 50%],
    offset: List<Length, 2> = [0pt, 0pt]
): Element
```

`Attach(card, badge, at=[50%, 0%], origin=[50%, 100%], offset=[0pt, -6pt])` posiciona o centro inferior de `badge` 6 pontos acima do centro superior de `card` usando seus limites alinhados aos eixos após o layout e a rotação (excluindo filhos que transbordam) e monta ambos os elementos. Mantenha `child.position` em zero e anime `offset` para movimento relativo. Para uma demonstração ao vivo combinando `Attach` com uma câmera 2D panorâmica, consulte [Cenas 2D e 3D](elements/scenes.md#2d-scenes-and-cameras).

Para inspecionar a geometria estática inicial do layout antes da montagem (excluindo faixas de animação):

| Função | Retorna |
| --- | --- |
| `element_bounds(item, within=group)` | Pontos `{min, max}` relativos ao centro da tela. |
| `element_anchor(item, at=[50%, 50%], within=group)` | Ponto em uma âncora percentual nos limites de `item`. |
| `local_to_world(item, point, within=group)` | Mapeia das coordenadas locais de `item` (origem no canto superior esquerdo em `Box`) para coordenadas da tela. |
| `world_to_local(item, point, within=group)` | Mapeamento inverso das coordenadas da tela para as coordenadas locais de `item`. |

Omitir `within` calcula o layout de `item` isoladamente.
