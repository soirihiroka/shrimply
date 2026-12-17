# Formas e ícones

## Caminhos vetoriais

Use `Path` para desenhar polilinhas, arcos circulares e formas vetoriais fechadas. Cada segmento começa onde o segmento anterior terminou: `{to = [x, y]}` desenha uma linha reta e `{center = [cx, cy], sweep = angle}` traça um arco ao redor de `center` (ângulos positivos giram no sentido horário; `360deg` desenha um círculo completo).

```ebi-demo-open
mut head = 0.25

Path(start=[-110pt, -24pt], segments=[
    {to=[-58pt, -24pt]},
    {center=[-58pt, 0pt], sweep=90deg},
    {to=[-34pt, 32pt]},
], width=6pt, cap="round", fill=Color("blue2"))

Path(position=[18pt, 0pt], start=[26pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, fill=Color("purple3"))

Path(position=[102pt, 0pt], start=[28pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, width=5pt, cap="round", progress=head, span=0.35, fill=Color("orange3"))

animate(head, to=1, duration=1.8s, ease="linear")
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
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Catálogo | `variant` |
| --- | --- | --- |
| `"adw"` (padrão) | Adwaita e GNOME Icon Development Kit | `"symbolic"` (sufixo `-symbolic` opcional em `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (padrão), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (padrão), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Defina uma dimensão (`width` ou `height`) para escalar proporcionalmente, ou ambas para centralizar o ícone nessa caixa preservando a proporção. Você também pode chamar `Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
