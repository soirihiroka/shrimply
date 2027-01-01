# Manim

O Shrimply pode colocar uma cena do [3b1b Manim](https://github.com/3b1b/manim) na
linha do tempo. A cena é renderizada no tamanho da tela e na taxa de quadros do projeto, com um
fundo transparente.

Arquivos Manim precisam de aprovação antes de serem executados. Consulte [Confiança da fonte](../integrations.md#source-trust).

Cenas do Manim funcionam apenas em projetos locais de desktop e não são compatíveis com projetos compartilhados do [Project Server](../../servers/project-server.md) nem com o [editor web](../web.md). Como o Manim executa Python diretamente em arquivos locais e pode importar módulos irmãos ou ativos externos, renderize cenas do Manim em arquivos de mídia antes de adicioná-las a um projeto compartilhado.

## Criar uma cena

O Shrimply usa uma versão fixada do ManimGL. No Windows e no Flatpak, na primeira
vez em que você abrir uma cena do Manim, o Shrimply baixa o ambiente Manim e
o armazena em cache para uso offline. O Windows usa `uv` da variável de ambiente `UV`
ou do seu `PATH` quando disponível. Caso contrário, o Shrimply baixa e verifica
`uv.exe` e o mantém em `%LOCALAPPDATA%\Shrimply\uv`.

Os arquivos de cena importam `manimlib` e definem pelo menos uma subclasse `Scene`.

```python
from manimlib import *


class HelloShrimply(Scene):
    def construct(self):
        square = Square()
        circle = Circle()
        circle.set_fill(BLUE, opacity=0.5)

        self.play(ShowCreation(square))
        self.wait()
        self.play(ReplacementTransform(square, circle))
        self.wait()
```

As chamadas `play` e `wait` da cena determinam sua duração. O Shrimply atualiza
o item da linha do tempo para essa duração após o carregamento da cena. Uma cena sem
nenhuma chamada `play` ou `wait` se torna um único quadro estático.

## Importar e editar uma cena

Importe o arquivo `.py` para uma faixa de vídeo com **Importar mídia…** ou arraste-o
para a linha do tempo. Selecione o item para abrir seus controles do Manim no inspetor.

Se o arquivo definir várias classes de cena, escolha uma com o controle **Cena**.
Alterar a cena limpa os valores dos parâmetros da cena selecionada anteriormente.
**Anti-aliasing** suaviza as bordas e leva mais tempo.

Após editar o código-fonte Python, clique no botão de recarregar no inspetor do Manim
para reconstruir a cena e atualizar sua lista de cenas e parâmetros. Erros do Python
aparecem no mesmo inspetor.

## Expor parâmetros no inspetor

`shrimply_manim` transforma valores Python em controles do inspetor. Cada chamada
retorna o valor definido no Shrimply, ou o padrão se ainda não tiver sido definido.
O Shrimply fornece `shrimply_manim` ao carregar a cena. Ele não faz parte
do Manim oficial.

Chame as funções dentro de `construct` para que cada cena exponha apenas os seus próprios
controles:

```python
from fractions import Fraction

from manimlib import *
from shrimply_manim import use_color, use_fraction, use_float, use_option


class ReflectedScene(Scene):
    def construct(self):
        radius = use_float(
            1.0,
            min=0.25,
            max=3.0,
            step=0.25,
            key="radius",
            label="Radius",
        )
        color = use_color("blue3", key="color", label="Color")
        entrance = use_option(
            ["Draw", "Fade"],
            key="entrance",
            label="Entrance",
        )
        hold = use_fraction(
            Fraction(1, 2),
            key="hold",
            label="Hold time",
        )

        circle = Circle(radius=radius)
        circle.set_fill(color, opacity=0.5)
        if entrance == "Draw":
            self.play(ShowCreation(circle))
        else:
            self.play(FadeIn(circle))
        self.wait(hold)
```

### Controles disponíveis

| Função | Controle do inspetor | Opções úteis |
| --- | --- | --- |
| `use_int(default=0)` | Campo de número inteiro | `min`, `max` e `step` positivo |
| `use_float(default=0.0)` | Campo decimal | `min`, `max` e `step` positivo |
| `use_fraction(default=Fraction(0))` | Campo decimal exato | Use para durações e outros valores que devem permanecer exatos |
| `use_color(default="blue3")` | Seletor de cor | Um valor `#RRGGBB` ou uma cor Adwaita de `blue1` a `blue5`, e da mesma forma para green, yellow, orange, red, purple, brown, light e dark |
| `use_option(options, default=None)` | Menu de escolha | Uma sequência não vazia de strings únicas; a primeira é o padrão quando `default` é omitido |
| `use_bool(default=False)` | Interruptor | `True` ou `False` |
| `use_string(default="")` | Campo de texto de linha única | Qualquer string |

Cada função também aceita os argumentos somente nomeados `key` e `label`.
`label` é o nome exibido no inspetor. `key` é a identidade estável
usada para salvar o valor no projeto.

### Diretrizes de parâmetros

* Dê a cada parâmetro uma `key` explícita e única. Uma chave gerada segue
  a ordem de chamada, portanto adicionar ou mover um parâmetro pode associar um valor salvo ao
  controle errado.
* Mantenha as chamadas incondicionais e em uma ordem estável, para que o inspetor permaneça
  estável quando outro parâmetro mudar.
* Trate o tipo de uma chave como fixo. Se o tipo mudar, escolha uma nova chave ou redefina
  o parâmetro no inspetor.
* Um parâmetro no escopo do módulo, incluindo um em um módulo irmão que a cena
  importa, aparece em todas as cenas do arquivo. Valores específicos da cena pertencem
  a `construct`.
