# Linha do tempo

## Faixas

| Faixa | Conteúdo |
| --- | --- |
| Vídeo | Gravações, imagens, texto, formas, desenhos Paint, cenas 3D e clipes procedurais. Faixas superiores são desenhadas sobre as inferiores. |
| Áudio | Música, diálogos, gravações e fala gerada. |
| Legendas | Legendas sincronizadas que você pode renderizar no vídeo ou [exportar separadamente](export.md#captions-and-plain-text). |
| Comentários | Anotações codificadas por cor na linha do tempo, excluídas da pré-visualização e da exportação. |

Clique em <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="Adicionar"> **Adicionar**
no cabeçalho de uma faixa (ou arraste arquivos do gerenciador de arquivos ou da Bandeja de mídia) para colocar
mídia no indicador de reprodução. Quando várias faixas do mesmo tipo estão selecionadas, o
arquivo é adicionado a cada uma delas. Itens recém-criados param antes do próximo clipe nessa
faixa.

Para transformar legendas em texto editável, selecione uma ou mais legendas, clique com o botão direito em uma delas e escolha **Converter em clipes de texto**. Cada legenda selecionada vai para uma nova faixa de vídeo correspondente à sua faixa de origem e mantém seus tempos de início e fim. Legendas não selecionadas permanecem no lugar.

Para substituir uma faixa de legendas inteira, clique com o botão direito no cabeçalho dela e escolha **Converter em faixa de vídeo**. O texto convertido aparece no vídeo e não é mais incluído nas exportações de legendas. Desfazer restaura as legendas originais.

## Barra de ferramentas e modos de colisão ao arrastar

A barra vertical na borda esquerda da linha do tempo controla o encaixe magnético,
as ferramentas do ponteiro e o que acontece quando um clipe arrastado se sobrepõe a clipes existentes:

| Grupo | Ferramenta | Atalho | Comportamento |
| --- | --- | --- | --- |
| Encaixe | Ímã | <kbd>N</kbd> | Encaixa movimentações, aparas e cortes no indicador de reprodução, nas bordas dos clipes, nos ciclos de repetição e nas [batidas detectadas](#beat-detection). |
| Cursor | Ponteiro | <kbd>V</kbd> | Seleciona, arrasta e apara clipes (<kbd>Alt+X</kbd> alterna entre Ponteiro e Corte). |
| Cursor | Corte | <kbd>C</kbd> | Clique em um clipe para dividi-lo naquele quadro. |
| Modo de arrasto | Sobrescrever / Inserir | <kbd>Alt+O</kbd> | Apara ou divide os clipes subjacentes onde você soltar um clipe. |
| Modo de arrasto | Bloquear | <kbd>Alt+B</kbd> | Para os clipes arrastados contra os clipes vizinhos na mesma faixa. |
| Modo de arrasto | Nova faixa | <kbd>Alt+N</kbd> | Coloca clipes em colisão em uma nova faixa em vez de sobrescrever. |

## Edição, grupos e sequências recolhidas

- Arraste a borda esquerda ou direita de um clipe para apará-lo, pressione <kbd>S</kbd> para dividir todas
  as faixas no indicador de reprodução (<kbd>Ctrl+K</kbd> / <kbd>⌘K</kbd> divide apenas os clipes
  selecionados) ou pressione <kbd>Q</kbd> e <kbd>W</kbd> para aparar em cascata o início ou o fim do clipe
  até o indicador de reprodução.
- Selecione clipes (ou clique em um espaço vazio de uma faixa) e pressione <kbd>D</kbd> ou
  <kbd>Delete</kbd> para excluir; use <kbd>Shift+D</kbd> ou <kbd>Shift+Delete</kbd>
  para excluir em cascata e fechar o espaço. No desktop, clique com o botão direito em um clipe de áudio e
  escolha **Remover silêncios** para cortar intervalos silenciosos automaticamente.
- Pressione <kbd>Ctrl+G</kbd> / <kbd>⌘G</kbd> para agrupar clipes para que se movam juntos
  (<kbd>Ctrl+Shift+G</kbd> / <kbd>⌘⇧G</kbd> desagrupa).
- Clique com o botão direito nos clipes selecionados e escolha **Recolher sequência** para aninhá-los diretamente na
  linha do tempo. Dentro de uma sequência recolhida expandida, clique com o botão direito para adicionar faixas acima
  ou abaixo, mover clipes de volta para fora ou escolher **Desvincular pasta** para separar
  uma cópia independente.

## Detecção de batidas

O Shrimply pode analisar clipes rítmicos e musicais para desenhar linhas de compasso e de batida na
linha do tempo, facilitando a edição sincronizada ao ritmo.

![Grade de detecção de batidas mostrando linhas de compasso verdes contínuas com pontos a cada quatro batidas e linhas de batida verdes tracejadas](../img/editor-beat-grid.svg)


### Ativar o encaixe nas batidas

O encaixe nas batidas usa a análise por clipe em conjunto com o encaixe da linha do tempo:

1. Selecione um clipe de áudio baseado em arquivo e ative **Detecção de batidas** na
   aba Efeito do inspetor (ou clique com o botão direito no clipe de áudio na linha do tempo e
   escolha **Habilitar detecção de batidas**).
2. Ative o Ímã (<kbd>N</kbd>) na barra de ferramentas.
3. Clique com o botão direito no cabeçalho à esquerda da régua de tempo para abrir o menu da Linha do tempo.
   Verifique se **Mostrar batidas** está ativado (padrão).

### Ler e limpar marcadores de batida

- A cada 4ª batida (um compasso) é desenhada uma linha verde contínua pelas faixas com um ponto verde
  no clipe de áudio; as batidas intermediárias desenham linhas verdes tracejadas. Ao afastar o zoom,
  as linhas de batida somem primeiro e, em níveis de zoom mais amplos, as linhas de compasso também.
- Os marcadores acompanham automaticamente a [velocidade de reprodução](effects.md#built-in-clip-cards) do clipe
  (incluindo reprodução reversa) e o modo de repetição, ajustando-se à grade de quadros
  do projeto.
- Clipes sem pulso estável informam *Nenhuma batida confiável detectada*. Os marcadores de batida
  são automáticos e não podem ser arrastados manualmente; desative **Detecção de batidas** no
  clipe para removê-los.

## Gravação e captura ao vivo

- Mova o indicador de reprodução para o tempo inicial e clique no ícone Gravar no cabeçalho de uma faixa de vídeo ou de áudio. A reprodução é executada durante a captura e para automaticamente antes do próximo clipe nessa faixa.
- Clique com o botão direito no ícone Gravar de uma faixa para escolher entre entradas de microfone, **Gravação de tela** (desktop) ou entradas de câmera (web).
- Escolha **Adicionar → Adicionar clipe… → Vídeo ao vivo** ou **Microfone ao vivo** para colocar um espaço de captura reutilizável na linha do tempo e controlar a gravação pelo Inspetor.
- No Android, selecione um clipe **Vídeo ao vivo** e escolha uma câmera em **Entrada ao vivo**. Toque em **Ativar câmera** para um projeto local ou **Compartilhar câmera com o projeto** para um projeto compartilhado. Permita o acesso à câmera e toque em **Gravar clipe**. A captura é somente de vídeo. Sair do editor para a câmera.

## Atalhos de teclado e predefinições

Pressione <kbd>Ctrl+?</kbd> / <kbd>⌘?</kbd> (ou escolha **Atalhos** no
menu do projeto) para pesquisar e personalizar combinações nos nove escopos, ou
importar e exportar arquivos `shrimply-shortcuts.toml`. O seletor de predefinições inclui
Shrimply (padrão), Premiere Pro, DaVinci Resolve, Final Cut Pro, Kdenlive,
VEGAS Pro, CapCut, Windows e Bog.

| Atalho padrão | Ação |
| --- | --- |
| <kbd>Space</kbd>, <kbd>K</kbd>, <kbd>L</kbd> | Reproduzir/Pausar, Pausar e Reproduzir para frente (pressione <kbd>L</kbd> novamente para aumentar a velocidade) |
| <kbd>Left</kbd> / <kbd>Right</kbd> (<kbd>Shift</kbd> para ±5) | Avançar ou recuar 1 quadro (ou 5 quadros) |
| <kbd>Up</kbd> / <kbd>Down</kbd> | Pular para o ponto de edição anterior ou seguinte |
| <kbd>S</kbd> / <kbd>Ctrl+K</kbd> (<kbd>⌘K</kbd>) | Dividir todas as faixas / dividir clipes selecionados no indicador de reprodução |
| <kbd>Q</kbd> / <kbd>W</kbd> | Aparar em cascata o início ou o fim do clipe até o indicador de reprodução |
| <kbd>D</kbd> / <kbd>Shift+D</kbd> | Excluir seleção ou espaço / excluir seleção em cascata |
| <kbd>Ctrl+D</kbd> (<kbd>⌘D</kbd>) / <kbd>Ctrl+R</kbd> (<kbd>⌘R</kbd>) | Duplicar seleção / alterar velocidade do clipe |
| <kbd>Ctrl+Shift+V</kbd> (<kbd>⌘⇧V</kbd>) | Substituir propriedades nos clipes selecionados |
| <kbd>Z</kbd> / <kbd>F11</kbd> (<kbd>⌘⌃F</kbd>) | Alternar zoom da linha do tempo / pré-visualização em tela cheia |
