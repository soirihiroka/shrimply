# Formas e ícones

## Caminhos vetoriais

Use `Path` para desenhar polilinhas, arcos circulares e formas vetoriais fechadas. Cada segmento começa onde o segmento anterior terminou: `{to = [x, y]}` desenha uma linha reta e `{center = [cx, cy], sweep = angle}` traça um arco ao redor de `center` (ângulos positivos giram no sentido horário; `360deg` desenha um círculo completo).

```ebi-demo-open
mut turn = 0.25

let ribbon = Path(
    position = [-145pt, 0pt],
    start = [-38pt, 34pt],
    segments = [
        { to = [-38pt, -12pt] },
        { center = [-19pt, -12pt], sweep = 180deg },
        { to = [0pt, 12pt] },
        { center = [19pt, 12pt], sweep = -180deg },
        { to = [38pt, -34pt] },
    ],
    width = 6pt,
    cap = "round",
    fill = LinearGradient(
        angle = 35deg,
        stops = [{ offset = 0, color = Color("blue2") }, { offset = 1, color = Color("green2") }]
    )
)

let arch = Path(
    position = [0pt, 0pt],
    start = [-32pt, 34pt],
    segments = [
        { to = [-32pt, -2pt] },
        { center = [0pt, -2pt], sweep = 180deg },
        { to = [32pt, 34pt] },
    ],
    closed = true,
    fill = LinearGradient(
        angle = 135deg,
        stops = [{ offset = 0, color = Color("purple2") }, { offset = 1, color = Color("purple4") }]
    )
)

let track = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }],
    closed = true,
    width = 6pt,
    fill = Color("dark2")
)
let sweep = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }, { center = [0pt, 0pt], sweep = 120deg }],
    width = 6pt,
    cap = "round",
    progress = turn,
    span = 0.25,
    fill = Color("orange3")
)

arch
track
sweep
<Animation>
    <Animation flow="sequence">
        {ribbon.create(duration = 1s)}
        {wait(400ms)}
        {ribbon.uncreate(duration = 1s)}
    </Animation>
    <Animation flow="sequence">
        {arch.scale_to(1.12, duration = 1.2s, ease = "smootherstep")}
        {arch.scale_to(1, duration = 1.2s, ease = "smootherstep")}
    </Animation>
    {animate(turn, to = 1, duration = 2.4s, ease = "linear")}
</Animation>
```

- Caminhos abertos usam por padrão um traço de `1pt` (`width=1pt`). Caminhos fechados (`closed=true`) conectam o ponto final de volta a `start` e preenchem o interior, a menos que você defina explicitamente uma largura de traço `width`.
- `cap` aceita `"butt"` (padrão), `"round"` ou `"square"`; `join` aceita `"round"` (padrão), `"bevel"` ou `"miter"`.
- Em qualquer `Path` com traço, `progress` (`0..1`, padrão `1`) posiciona a ponta frontal como uma fração do comprimento do caminho e `span` (`0..1`, padrão `1`) limita a trilha visível atrás dela.
- Estilize caminhos com [cores ou gradientes lineares](../graphics.md) e anime-os com [métodos de animação](../animation.md#animation-methods) como `create()`, `write()` e `transform_to(...)`. Para deformar grades de coordenadas e polilinhas por uma função de mapeamento 2D, consulte [Grades e caminhos deformáveis](../charts/functions-and-data.md#deformable-grids-and-paths).

## Trilhas de movimento

`TracedPath(marker, window=850ms)` desenha uma trilha navegável seguindo a última janela `window` de `marker.position` (padrão `1s`). Monte `marker` depois da trilha para desenhá-lo por cima:

```ebi-scene
../scenes/traced_path.ebi
```

- Centralize o marcador (`x_align={Align.Center}`, `y_align={Align.Center}`), use coordenadas em pontos para `position` e coloque ambos os elementos no nível superior ou dentro de um mesmo `Box` de tamanho fixo com `absolute` no marcador (mantenha ambos fora de listas `sig` reativas).
- Aumente `samples` (padrão `64`) para curvas mais fechadas e estilize o traço com `width`, `fill`, `opacity`, `cap` e `join`.

## Ícones

Use `Icon` para renderizar ilustrações vetoriais escaláveis dos catálogos de ícones integrados do Ebi, coloridas com `fill` ou [utilitários de gradiente](../graphics.md#linear-gradients):

```ebi-demo-open
mut folder_size = 56pt

let folder = <Icon
    name="document-open-symbolic"
    set="adw"
    width={folder_size}
    fill="blue2"
    position={[-135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let mail = <Icon
    name="mail"
    set="fluent"
    variant="filled"
    w-56
    fill="light1"
    position={[0pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let star = <Icon
    name="star"
    set="material"
    variant="rounded"
    w-60
    bg-linear-to-br
    from-yellow1
    to-orange3
    position={[135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>

folder
mail
star

<Animation>
    <Animation flow="sequence">
        <Animation>
            {folder.shift([0pt, -28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(-14deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 84pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
        {wait(200ms)}
        <Animation>
            {folder.shift([0pt, 28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(0deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 56pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
    </Animation>
    <Animation flow="sequence" padding_start={250ms}>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 450ms, ease = "smootherstep")}
            {mail.scale_to(0.85, duration = 450ms, ease = "smootherstep")}
        </Animation>
        <Animation>
            {mail.shift([0pt, -48pt], duration = 650ms, ease = "spring")}
            {mail.scale_to(1.32, duration = 650ms, ease = "spring")}
            {mail.fill_to(Color("green2"), duration = 650ms)}
        </Animation>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 550ms, ease = "smootherstep")}
            {mail.scale_to(1, duration = 550ms, ease = "smootherstep")}
            {mail.fill_to(Color("light1"), duration = 550ms)}
        </Animation>
    </Animation>
    <Animation padding_start={450ms}>
        <Animation flow="sequence">
            <Animation>
                {star.shift([0pt, -26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1.4, duration = 750ms, ease = "smootherstep")}
            </Animation>
            <Animation>
                {star.shift([0pt, 26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1, duration = 750ms, ease = "smootherstep")}
            </Animation>
        </Animation>
        {star.rotate_to(360deg, duration = 1.5s, ease = "smootherstep")}
    </Animation>
</Animation>
```

| `set` | Catálogo | `variant` |
| --- | --- | --- |
| `"adw"` (padrão) | Adwaita e GNOME Icon Development Kit | `"symbolic"` (sufixo `-symbolic` opcional em `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (padrão), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (padrão), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Defina uma dimensão (`width` ou `height`) para escalar proporcionalmente, ou ambas para centralizar o ícone nessa caixa preservando a proporção. Você também pode chamar `Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
