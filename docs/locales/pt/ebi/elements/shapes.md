# Formas e ícones

Use `Path` para desenhar linhas, arcos, círculos e formas fechadas. Cada segmento começa no ponto final anterior. Uma linha nomeia seu ponto final com `to`. Um arco nomeia seu `center` e `sweep`. A distância do ponto atual até o centro define o raio. Ângulos positivos varrem no sentido horário, ângulos negativos varrem no sentido anti-horário e 360 graus formam um círculo completo.

```ebi-demo-open
Path(start = [-52pt, -24pt], segments = [
    {to = [0pt, -24pt]},
    {center = [0pt, 0pt], sweep = 90deg},
    {to = [24pt, 32pt]},
], width = 6pt, cap = "round", fill = Color("blue2"))

Path(position = [95pt, 0pt], start = [24pt, 0pt],
    segments = [{center = [0pt, 0pt], sweep = 360deg}],
    closed = true, fill = Color("purple3"))
```

Um caminho aberto usa um traço de 1pt por padrão. Defina `width` para alterá-lo. Um caminho fechado une seu primeiro e último pontos e preenche a área delimitada, a menos que você defina uma largura de traço. `cap` aceita `"butt"` (padrão), `"round"` ou `"square"`. `join` aceita `"round"` (padrão), `"bevel"` ou `"miter"`.

Use [cores e gradientes](../types/colors.md) para o preenchimento e [métodos de animação](../animation.md#animation-methods) para mover ou revelar caminhos. Use `Box` para elementos retangulares que também precisem de layout ou cantos arredondados.

## Ícones

Use `Icon` para desenhar a partir de um conjunto de ícones incluído. Use `fill` ou utilitários de gradiente para colorir a arte, incluindo seus traços. Os ícones são caminhos vetoriais e escalam com a cena.

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Arte | `variant` |
| --- | --- | --- |
| `adw` (padrão) | Adwaita e o GNOME Icon Development Kit | `symbolic` |
| `fluent` | Microsoft Fluent UI System Icons | `regular` (padrão), `filled`, `light` |
| `material` | Google Material Symbols | `outlined` (padrão), `rounded`, `sharp`, `outlined-filled`, `rounded-filled`, `sharp-filled` |

Os nomes do Adwaita aceitam o sufixo opcional `-symbolic`. Fluent e Material usam nomes como `mail`, `arrow_left` e `calendar_month`. A disponibilidade varia conforme o ícone e a variante. A API oferece suporte a artes baseadas em caminhos e relata um erro para ícones que exigem imagens incorporadas ou efeitos SVG.

Um ícone usa seu tamanho de origem por padrão. Defina `width` ou `height` para dimensioná-lo proporcionalmente. Se ambos forem definidos, a arte é centralizada dentro do quadro e mantém sua proporção. Ícones aceitam as propriedades habituais de layout e animação de elementos, incluindo opacidade, rotação e escala. Você também pode chamar `Icon("search", set = "material", width = 24pt, fill = Color("blue2"))`.
