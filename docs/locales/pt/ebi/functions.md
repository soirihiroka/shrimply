# Funções

Defina parâmetros tipados e um tipo de retorno para uma função e, em seguida, chame-a pelo nome ou com a [sintaxe de tags XML](syntax.md#xml-tag-syntax).

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

Funções genéricas suportam valores padrão de parâmetros de tipo (`<T = Data>`) e restrições (`<T: Numeric>`). Passe os argumentos de tipo na ordem de declaração ou nomeie-os, como em `choose<Right = String>(...)`. Argumentos posicionais precedem os nomeados. Um argumento de tipo omitido ainda pode ser inferido ou usar seu padrão declarado. Aliases de tipos genéricos também aceitam argumentos nomeados.

## Funções puras e capacidades

As funções são puras por padrão: elas podem ler seus argumentos, valores `let` externos imutáveis e funções auxiliares puras, além de poderem modificar variáveis locais temporárias. Ler ou gravar estado externo, receber sinais dinâmicos ou realizar leituras externas exige capacidades explícitas na declaração:

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` permite parâmetros mutáveis e escritas observáveis.
- `sig` permite parâmetros e retornos de sinais dinâmicos.
- `ref` permite ler estado externo mutável/de sinal ou recursos externos.

As capacidades fazem parte do tipo de uma função (como `fn (value: Number): Number` ou `fn<ref> (): Number`), e quem chama a função deve permitir todas as capacidades exigidas pelas funções chamadas. Expressões booleanas `assert(condition, message=...)` e consultas de dados somente leitura são puras.

## Parâmetros e retornos de sinal

Um parâmetro comum amostra o valor atual no momento da chamada. Marque um parâmetro e um tipo de retorno com `sig` (e dê à função a capacidade `<sig>`) para manter os valores dinâmicos:

```ebi
fn<sig> twice(sig value: Number): sig Number {
    return value * 2
}

mut count = 1
sig doubled = twice(count)
let saved = doubled
count = 2
assert(doubled == 4)
assert(saved == 2)
```

Um parâmetro `sig` também aceita constantes. Escreva `: sig List<Number>` para retornar uma lista dinâmica.

## Funções anônimas

Funções anônimas usam a mesma sintaxe de parâmetros e retorno tipados e capturam vínculos léxicos:

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## Aplicação parcial

Forneça um ou mais argumentos nomeados para uma função de cláusula única deixando pelo menos um argumento obrigatório em aberto para criar uma nova função para os parâmetros restantes. O Ebi verifica os tipos dos argumentos vinculados imediatamente. Assim que todos os argumentos obrigatórios são fornecidos, o Ebi chama a função e preenche quaisquer parâmetros opcionais omitidos com seus valores padrão.

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

Argumentos comuns vinculados são amostrados quando a função parcial é criada, enquanto parâmetros `sig` vinculados permanecem dinâmicos. Funções parciais podem ser passadas como argumentos, retornadas, armazenadas em registros ou listas ou passadas para [funções de GPU](#gpu-functions).

## Cláusulas de função com guarda

Uma função pode declarar múltiplas cláusulas disjuntas selecionadas por literais de string ou refinamentos numéricos:

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int` é um refinamento inteiro de `Number`. Comparações exigem unidades correspondentes (como `Duration <= 1s`). Os domínios das cláusulas devem ser comprovadamente disjuntos — cláusulas sobrepostas geram erro de compilação em vez de serem resolvidas pela ordem no código-fonte.

## Documentação de funções

Coloque linhas de comentário consecutivas com `#` ou `##` diretamente acima de uma declaração de função para documentá-la. O servidor de linguagem renderiza o resumo em Markdown no hover, no preenchimento automático e na ajuda de assinatura. Use `@param` para parâmetros, `@returns` para o resultado e `@example` para exemplos:

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

Escreva comentários de documentação separados acima das cláusulas sobrecarregadas para descrever cada cláusula.

## Funções de GPU

Uma função Ebi que recebe `ctx: ShaderContext` e retorna uma `Color` pode ser executada na GPU por texel por meio de `ShaderTexture` ou `Material.shader`. Use a [aplicação parcial](#partial-application) para vincular uniforms e parâmetros `sig` dinâmicos pelo nome:

```ebi-demo-open
fn<sig> rings(ctx: ShaderContext, sig phase: Number, shadow: Color, tint: Color): Color {
    let x = ctx.aspect * (2 * ctx.u - 1) - 0.26 * cos(phase)
    let y = 2 * ctx.v - 1 - 0.26 * sin(phase)
    let distance = hypot(x, y)
    let wave = 0.5 + 0.5 * cos(20 * distance - 3 * phase)
    let glow = wave * wave / (1 + 1.15 * distance * distance)
    return Rgb(
        lerp(shadow.to_rgb().red, tint.to_rgb().red, glow),
        lerp(shadow.to_rgb().green, tint.to_rgb().green, glow),
        lerp(shadow.to_rgb().blue, tint.to_rgb().blue, glow),
    )
}

fn<sig> plasma(ctx: ShaderContext, sig phase: Number): Color {
    let x = ctx.aspect * (2 * ctx.u - 1)
    let y = 2 * ctx.v - 1
    let flow_x = x + 0.38 * sin(2 * y + 0.95 * cos(3 * x + phase))
    let flow_y = y + 0.33 * cos(2.4 * x - 0.95 * sin(3 * y - phase))
    let current = sin(3.8 * flow_x + 2.6 * flow_y + 1.4 * sin(2.7 * flow_y - phase))
    let shear = cos(1.7 * flow_x - 4.6 * flow_y + 1.2 * sin(2.1 * flow_x + phase))
    let seam = sin(4.5 * flow_y + 2.4 * flow_x + 1.6 * current)
    let glow = 0.5 + 0.24 * current + 0.18 * shear + 0.08 * seam
    let rim = 1 - abs(seam)
    let hue = TAU * (0.56 + 0.89 * glow - 0.21 * shear)
    let highlight = glow * glow * (0.6 * glow + 0.18 * rim * rim)
    let chroma = 0.5 * glow * (1 - highlight)
    return Rgb(
        highlight + chroma * (1 + cos(hue)),
        highlight + chroma * (1 + cos(hue - TAU / 3)),
        highlight + chroma * (1 + cos(hue + TAU / 3)),
    )
}

mut progress = 0
sig phase = TAU * progress
let ripple_shader = rings(phase = phase, shadow = Color("dark4"), tint = Color("blue1"))
let plasma_shader = plasma(phase = phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = plasma_shader)}/>
    </Box>
</Box>
animate(progress, to = 1, duration = 6s, ease = "linear")
```

### `ShaderContext` e subconjunto suportado

- `ctx.u`, `ctx.v` e `ctx.uv` fornecem coordenadas normalizadas a partir do canto superior esquerdo.
- `ctx.resolution` fornece o tamanho da textura em pixels, `ctx.aspect` é a largura dividida pela altura e `ctx.dpi` fornece o DPI da viewport.
- Argumentos vinculados permanecem com verificação de tipo; parâmetros `sig` vinculados são amostrados a cada quadro e atualizam a textura da GPU automaticamente.
- Omita `size` em `ShaderTexture` para corresponder às dimensões em pixels do quadro de `Image`, ou passe `size` para uma [Textura](types/textures.md) de resolução fixa.
- Tipos de entrada vinculados suportados: `Number` sem unidade, `Bool`, `Color` e listas numéricas de tamanho fixo.
- Construções de corpo suportadas: aritmética, comparações, `let`, `if`, `return`, indexação constante de lista, `Rgb`, `Color` literal, leituras de canal RGB, funções matemáticas suportadas e chamadas diretas a auxiliares puras. A avaliação na GPU usa floats de 32 bits; retorne canais de cor finitos e normalizados.

### Matemática na CPU e na GPU

O código Ebi comum e os shaders de textura, material, vértice e fragmento compartilham operações escalares e vetoriais. As operações escalares incluem `fract`, `lerp`, `smoothstep`, `clamp` e trigonometria. As operações vetoriais incluem `dot`, `norm`, `normalize` e `cross`. Use listas de comprimento fixo de dois a quatro números para vetores de shader e de três números para `cross`. Normalizar um vetor nulo retorna zero.

Ambas as funções de ruído de gradiente recebem uma `List<Number, 2>` de dois elementos e retornam `[value, dx, dy]`, em que `dx` e `dy` são as derivadas parciais analíticas em relação às coordenadas de entrada. Use-as em código Ebi comum e em shaders de vértice e fragmento de malha.

| Função | Grade e interpolação |
| --- | --- |
| `perlin_noise([x, y])` | Ruído de Perlin aprimorado com interpolação quíntica em uma grade quadrada. |
| `simplex_noise([x, y])` | Ruído de gradiente Simplex com atenuação radial em uma grade triangular. |

### Exportar WGSL

`shader_wgsl(shader = ripple_shader)` retorna o código-fonte de computação WGSL gerado sem executar um passo de GPU. Um host WebGPU vincula uma textura de armazenamento RGBA8 no grupo 0, vinculação 0, e despacha em grupos de trabalho de 8×8. A vinculação 1 é um buffer somente leitura empacotado de floats de 32 bits começando com o DPI seguido pelos argumentos vinculados nos deslocamentos nomeados no código gerado (`Bool` usa 0/1; `Color` usa canais sRGBA diretos).
