# Animação

O Ebi organiza as animações no tempo da mesma forma que um [Box](layout.md) organiza os elementos no espaço. Uma `Animation` agenda seus filhos. Seus atributos `gap`, `padding` e `margin` recebem durações como `250ms`, enquanto as formas continuam usando pontos ou porcentagens para suas posições.

```ebi-demo-open
fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} font_weight={650} fill="light1" position={[x, 37%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let rise = [0%, -44%]
let fall = [0%, 44%]

fn bob(item: Element, leg: Duration): Animation {
    return <Animation flow="sequence">
        {item.shift(rise, duration=leg, ease="smootherstep")}
        {item.shift(fall, duration=leg, ease="smootherstep")}
    </Animation>
}

fn square(x: Percent, color: Color): Element {
    return <Box w-32 h-32 rounded-6 fill={color} position={[x, 16%]}
        x_align={Align.Center} y_align={Align.Center} />
}

let blue = square(-33%, Color("blue3"))
let violet = square(-11%, Color("purple3"))
let orange = square(11%, Color("orange2"))
let green = square(33%, Color("green3"))

<Animation>
    {caption(-33%, "Parallel")}
    {caption(-11%, "Sequence")}
    {caption(11%, "Offset")}
    {caption(33%, "Repeat")}
    {blue}{violet}{orange}{green}
</Animation>

<Animation duration={3s}>
    <Animation flow="parallel">
        {bob(blue, 950ms)}
        {blue.rotate_to(180deg, duration=1.9s, ease="linear")}
    </Animation>
    <Animation flow="sequence" padding={150ms} gap={180ms}>
        {violet.shift(rise, duration=650ms, ease="smootherstep")}
        <Animation margin_start={150ms}>
            {violet.rotate_to(180deg, duration=650ms, ease="linear")}
        </Animation>
        {violet.shift(fall, duration=650ms, ease="smootherstep")}
    </Animation>
    <Animation position_mode="absolute" offset={750ms}>
        {bob(orange, 650ms)}
    </Animation>
    {bob(green, 350ms).repeat(4)}
</Animation>
```


## Fluxo e espaçamento

| Controle | Efeito na linha do tempo |
| --- | --- |
| `flow="parallel"` | Os filhos são executados juntos por padrão. Cada um tem sua própria duração. Um grupo com dimensionamento automático assume o maior intervalo dentro do fluxo mais o seu próprio `padding`. |
| `flow="sequence"` | Os filhos são reproduzidos em ordem. As instruções de animação de nível superior também são reproduzidas em ordem. |
| `gap` | Insere tempo entre filhos adjacentes em uma sequência. |
| `stagger={150ms}` | No fluxo paralelo, adiciona 150ms ao atraso inicial de cada filho seguinte. Filhos absolutos mantêm seu próprio tempo e não contam para o atraso. |
| `padding`, `padding_start`, `padding_end` | Reservam tempo no início e no fim de um grupo. `padding` define ambos os lados, e os atributos específicos de cada lado podem sobrescrevê-lo. |
| `margin`, `margin_start`, `margin_end` | Reservam tempo ao redor de um filho no fluxo do seu pai. `margin` define ambos os lados. |
| `wait(500ms)` | Adiciona uma pausa explícita como filho ou instrução de nível superior. |
| `wait_until("reveal", at=2s)` | Mantém a cena atual até dois segundos a partir do início da fonte Ebi. |


### Sincronizar com narração

Use `wait_until` diretamente no script de entrada, uma vez para cada nome literal único. Uma marcação (cue) deve ocorrer no fim da animação anterior ou depois dele. A próxima ação começa na marcação, portanto editar uma pausa anterior mantém as marcações seguintes em seus tempos especificados.

```ebi-scene
scenes/cues.ebi
```

No Shrimply, arraste um nome ao longo da parte inferior do clipe Ebi para alterar seu tempo nesse clipe. O marcador se ajusta a um quadro do projeto e permanece dentro das pausas disponíveis. Solte para salvar uma edição ou desfaça para restaurar o tempo anterior. As alças de corte do clipe têm precedência nas bordas. Os rótulos aparecem na passagem original no nível superior. Você também pode editar o tempo no inspetor, inclusive quando os rótulos estiverem próximos demais para aparecer. A CLI aceita uma substituição de duração como `--set cue.reveal='"3/2s"'`.

## Alinhar trabalho em uma duração fixa

Defina o atributo `duration` de um grupo para dar a ele uma janela de tempo. Use `justify` para distribuir o tempo restante dentro dessa janela, após `padding`, `gap` e `margin`. Cada quadrado abaixo tem a mesma subida, o mesmo retorno e a mesma janela de três segundos.

```ebi-demo-open
type Alignment = "start" | "center" | "end" | "between" | "around" | "evenly"

fn compare(x: Percent, mode: Alignment): Animation {
    let tile = <Box w-22 h-22 rounded-5 bg-blue3 position={[x, 20%]}
        x_align={Align.Center} y_align={Align.Center} />
    return <Animation>
        <Text font_size={10pt} fill="light1" position={[x, 39%]}
            x_align={Align.Center} y_align={Align.Center}>{mode}</Text>
        {tile}
        <Animation flow="sequence" duration={3s} justify={mode}>
            {tile.shift([0%, -50%], duration=550ms, ease="smootherstep")}
            {tile.shift([0%, 50%], duration=550ms, ease="smootherstep")}
        </Animation>
    </Animation>
}

<Animation>
    {compare(-40%, "start")}
    {compare(-24%, "center")}
    {compare(-8%, "end")}
    {compare(8%, "between")}
    {compare(24%, "around")}
    {compare(40%, "evenly")}
</Animation>
```

- `start`, `center` e `end` posicionam a sequência como um bloco. No fluxo paralelo, `center` e `end` alinham cada filho individualmente em relação à janela.
- `between` coloca todo o tempo restante entre os movimentos, de modo que esse quadrado passa mais tempo no topo.
- `around` dá às extremidades externas metade do tempo restante dado ao espaço entre os movimentos. `evenly` distribui a mesma proporção para cada espaço.

## Dimensionar, deslocar e recortar um grupo

| Controle | Efeito na linha do tempo |
| --- | --- |
| `duration="auto"` | O padrão. Mede os filhos do grupo que participam do fluxo. |
| `duration="match_parent"` | Usa a duração de conteúdo do pai restrito após o `padding` e as margens do filho. Forneça ao pai uma duração fixa ou uma duração resolvida a partir do próprio pai dele. |
| `offset` | Desloca um filho para mais cedo ou mais tarde em relação ao seu início agendado. Um filho relativo mantém sua posição original na sequência. |
| `position_mode="absolute"` | Posiciona um filho a partir do início do conteúdo do pai, somado ao seu `offset` e à sua margem inicial. Ele ocupa tempo zero no fluxo do pai. |
| `overflow="hidden"` | O padrão. Recorta as ações dos filhos à janela do grupo. Um movimento recortado mantém o valor atingido na fronteira. |
| `overflow="visible"` | Permite que os filhos continuem sendo executados além da janela do grupo, dentro de quaisquer limites de tempo envolventes. |


```ebi-demo-open
fn marker(x: Percent, color: Color): Element {
    return <Box w-30 h-30 rounded-6 fill={color} position={[x, 18%]}
        x_align={Align.Center} y_align={Align.Center} />
}

fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} fill="light1" position={[x, 39%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let blue = marker(-33%, Color("blue3"))
let purple = marker(-11%, Color("purple3"))
let orange = marker(11%, Color("orange2"))
let green = marker(33%, Color("green3"))
let rise = [0%, -46%]
let fall = [0%, 46%]

fn round_trip(item: Element, clipping: "hidden" | "visible"): Animation {
    return <Animation flow="sequence" duration={1.5s} overflow={clipping}>
        {item.shift(rise, duration=1s, ease="linear")}
        {item.shift(fall, duration=1s, ease="linear")}
    </Animation>
}

<Animation>
    {caption(-33%, "Fill time")}
    {caption(-11%, "Start early")}
    {caption(11%, "Clip")}
    {caption(33%, "Overflow")}
    {blue}{purple}{orange}{green}
</Animation>

<Animation duration={3s} padding={250ms}>
    <Animation duration="match_parent" target={blue}>
        <MoveTo to={Curve(points=[[-33%, 18%], [-33%, -28%], [-33%, 18%]])}
            duration="match_parent" ease="linear" />
    </Animation>
    <Animation flow="sequence" padding_start={250ms} gap={150ms}>
        <Animation offset={-250ms}>
            {purple.shift(rise, duration=750ms, ease="linear")}
        </Animation>
        {purple.shift(fall, duration=750ms, ease="linear")}
    </Animation>
    {round_trip(orange, "hidden")}
    {round_trip(green, "visible")}
</Animation>
```

## Reutilizar e repetir um plano

Atribua uma `Animation` a uma variável ou retorne-a de uma função e, em seguida, posicione-a onde deseja que seja reproduzida. O `bob` da demonstração retorna uma sequência. `bob(green, 350ms).repeat(4)` a reproduz quatro vezes ao lado dos outros objetos. Use `.repeat(forever)` para um ciclo positivo e finito que continua em execução. Uma janela envolvente fixa pode recortar um loop indefinido. Use `wait(forever)` para manter o quadro atual indefinidamente.

## Métodos de animação

Chame esses métodos em um elemento ou em uma lista de elementos. Uma ação exibe seu alvo quando começa. Exiba um elemento visual mais cedo colocando seu nome ou XML diretamente no script ou como filho de uma `Animation`. Defina `duration` e `ease` conforme necessário. A duração padrão é `300ms`. O movimento usa `"spring"` por padrão, enquanto esmaecimento, preenchimento e revelação usam `"smootherstep"` por padrão.

| Método | Efeito |
| --- | --- |
| `move_to([x, y])`, `shift([dx, dy])` | Define uma posição ou adiciona um deslocamento. Use comprimentos ou porcentagens. |
| `rotate_to(angle)`, `scale_to(number)` | Gira ou redimensiona. Um `Box` gira em torno do centro do seu retângulo de layout resolvido. |
| `transform_to(to)` | Transforma uma forma em uma forma de destino mantendo a identidade do receptor. |
| `transform_from_copy(from)` | Anima o receptor a partir de uma cópia da origem, deixando a origem no lugar. |
| `fill_to(color)` | Altera o preenchimento. |
| `fade_in()`, `fade_out()` | Anima a opacidade. |
| `create()`, `uncreate()` | Desenha ou apaga um contorno vetorial. |
| `write()`, `unwrite()` | Traça e preenche ou apaga um contorno. |
| `grow_from_center()`, `shrink_to_center()` | Redimensiona um elemento de tamanho fixo, centralizado e sem rotação. |
| `expand_x(origin=50%)`, `stretch_x_to(number, origin=50%)` | Revela ou redimensiona horizontalmente a partir de uma origem. |
| `ripple(origin=[0.5, 0.5], tint=..., grain=1)` | Reproduz uma onda de pressão transitória em um `Box` (`[0, 0]` no canto superior esquerdo até `[1, 1]` no canto inferior direito; duração padrão `825ms`). |

Use `animate(input, to=value, duration=1s)` para alterar uma [variável mutável](variables.md). Passe `curve=` para animar por meio de [quadros-chave](types/curves.md).

### Tags XML de animação

Cada método de animação de elemento também possui uma tag correspondente com inicial maiúscula (como `<MoveTo>`, `<Shift>`, `<RotateTo>`, `<ScaleTo>`, `<FadeIn>`, `<FadeOut>`, `<FillTo>`, `<Create>`, `<Write>`, `<TransformTo>` e `<Ripple>`) que herda `target={element}` de um grupo `<Animation target={...}>` envolvente (como no exemplo `duration="match_parent"` acima).

### Transformar formas

```ebi-scene
scenes/transform.ebi
```


Passe listas do mesmo tamanho para transformar várias formas juntas. O pareamento segue a ordem da lista. Com `match_shapes=true`, geometrias locais idênticas são pareadas primeiro, ignorando posição, rotação, escala e cor. As formas restantes são pareadas em ordem.

Use elementos `Path` estáticos ou elementos `Box` vazios com comprimentos fixos e preenchimentos sólidos. Pareie traços abertos com traços abertos, traços fechados com traços fechados e formas preenchidas com formas preenchidas. Use as mesmas coordenadas do pai, alinhamento, estilo de traço, borda, efeitos, esticamento e revelação para cada par. Para um caminho centralizado, defina ambos os alinhamentos do Box como `Align.Center`. Deixe preenchimento interno, recorte e materiais em um Box contêiner. A transformação controla forma, posição, rotação, escala, preenchimento e opacidade em conjunto.

## Verificações visuais

Use `assert(inside_canvas(card), at=1s)` para detectar um elemento fora da tela. Outras relações incluem `above`, `below`, `left_of`, `right_of`, `contains`, `overlaps`, `disjoint` e `touches`. Por exemplo, `always(one.above(two))` testa toda a animação.
