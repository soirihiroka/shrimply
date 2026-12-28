# Área de trabalho

Crie um projeto, defina as dimensões da tela e a taxa de quadros e trabalhe em
quatro painéis: o Inspetor à esquerda, a Pré-visualização no centro, os
Osciloscópios (Scopes) à direita e a Linha do tempo na parte inferior.

![Área de trabalho do Shrimply com o menu da Linha do tempo à esquerda da régua de tempo e o Monitor de áudio à direita](../img/editor-workspace-scopes.svg)

No desktop, escolha um novo arquivo `.shrimplydb` para cada projeto. Esse banco de dados armazena a linha do tempo, arquivos do projeto, referências de mídia, edições, ramificações e pontos de verificação. Mantenha a mídia original. Feche todas as sessões antes de copiar o banco de dados para garantir que as gravações pendentes no diário tenham sido gravadas no arquivo do projeto.

Abra **Configurações do projeto → Histórico** para ver o [gráfico de ramificações](../servers/project-server.md#shared-projects-and-version-history). **Mudar para esta versão** inicia a partir de qualquer revisão. A primeira edição cria uma ramificação. **Tornar padrão** altera qual ramificação será aberta na próxima vez. Escolha **Criar ponto de verificação…** em qualquer revisão para agrupar as edições desde o ponto de verificação anterior. Adicionar um ponto de verificação anterior divide o grupo automaticamente. As **Etiquetas** do projeto organizam os projetos no inicializador.

Use **Salvar como…** para escolher um formato. Um novo `.shrimplydb` abre uma cópia com todas as ramificações, revisões e pontos de verificação locais. Escolha um novo nome de arquivo e mantenha a mídia original disponível. Um instantâneo `.shrimp` contém apenas a revisão atual e mantém você na ramificação aberta. Abrir um instantâneo importa um novo banco de dados e deixa o arquivo original intacto.

## Controles do cabeçalho

- Alterne o Inspetor à esquerda (<kbd>Ctrl+1</kbd> / <kbd>⌘1</kbd>), a Linha do
  tempo inferior (<kbd>Ctrl+2</kbd> / <kbd>⌘2</kbd>) e o painel Scopes à direita
  pelos três botões de painel na barra de cabeçalho.
- Clique no nome do projeto para renomeá-lo, no ícone de controles deslizantes
  para Configurações do projeto (Configurações, Informações e Histórico), em
  **Exportar** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) para renderizar ou no ícone
  de menu para **Configurações** do aplicativo (<kbd>Ctrl+,</kbd> /
  <kbd>⌘,</kbd>) e **Atalhos** (<kbd>Ctrl+?</kbd> / <kbd>⌘?</kbd>).

## Inspetor, Bandeja de mídia e Origem

O painel esquerdo altera suas abas de acordo com a seleção atual:

| Seleção | Abas exibidas | Finalidade |
| --- | --- | --- |
| Nada selecionado | Bandeja de mídia | Pesquise arquivos do projeto, clique em **+** (Importar arquivo… ou Novo arquivo Ebi), arraste recursos para as faixas e gerencie a sincronização com o [Servidor de projetos](../servers/project-server.md). |
| Clipe de vídeo ou áudio | Efeito, Origem | Ajuste reprodução, transformações e [modificadores](effects.md) em Efeito, ou percorra a mídia de origem sem cortes no seu próprio relógio em Origem sem mover o indicador de reprodução da linha do tempo. Clique em Informações (ⓘ) para detalhes dos fluxos. |
| [Clipe do Ebi](media.md#ebi-clips) | Efeito, Origem (Origem / Pré-visualização) | Efeito mostra entradas de [`reflect(...)`](../ebi/variables.md#reflected-inputs) e conexões de Signals; Origem alterna entre o editor de código Ebi integrado e uma pré-visualização isolada da cena. |
| [Clipe de legenda](media.md#captions) | Texto, Efeito, Origem | Edite o texto e a direção da escrita em Texto, ou ative substituições de Layout e Aparência em Efeito. |
| [Transição](transitions.md) | Efeito, Origem | Escolha o tipo de transição e a curva em Efeito, ou reproduza uma demonstração A/B em Origem. |
| Faixa ou Comentário | Faixa / Inspecionar, ou Comentário | Ative ou desative faixas, defina o idioma da faixa de legendas ou edite notas na linha do tempo. |

## Barra de ferramentas de pré-visualização

Ao longo da borda esquerda da tela de Pré-visualização:

- Clique no número de FPS ao vivo para abrir o inspetor de desempenho (tempos de
  quadro, Limpar e Copiar JSON).
- Alterne as guias de área segura e alinhamento (role para ampliar a tela,
  arraste com o botão do meio para mover, clique com o botão do meio para
  ajustar).
- Quando um [Servidor de inferência](../servers/compute-server.md) fornece OCR,
  pause a reprodução e clique em Seleção de texto para destacar e copiar texto
  diretamente do quadro de vídeo renderizado.
- Selecionar um [clipe de pintura](effects.md#paint-clips-and-tools) adiciona as
  ferramentas de desenho vetorial e papel cebola (onion-skin) à mesma barra.

## Scopes e Monitor de áudio

O painel **Escopos** fica à direita do reprodutor. Escolha uma aba na parte superior ou abra **…** para ver as abas que não cabem. Arraste a divisória do painel para abrir espaço para mais abas. Selecionar um clipe abre sua visualização padrão, a menos que o Console esteja ativo.

| Clipe em foco | Aba padrão | Outras abas de análise |
| --- | --- | --- |
| Clipe de vídeo ou nenhuma seleção | Forma de onda | Desfile RGB |
| Clipe de áudio | Espectrograma | Espectro de frequência, Forma de onda estéreo, Forma de onda, Desfile RGB |
| Clipe Ebi | Elementos | Forma de onda, Desfile RGB |

Para clipes Ebi, selecione um elemento na árvore ou use o botão de ponteiro para escolhê-lo na pré-visualização. O painel inferior mostra as propriedades do elemento selecionado.

O **Console** mostra as mensagens de log recentes do editor em execução. Role para cima para pausar a rolagem automática e volte para a parte inferior para acompanhar novas mensagens. **Copiar** copia o histórico exibido. **Limpar** limpa esse histórico.

### Medidor de nível de áudio ao vivo

Clique com o botão direito no cabeçalho à esquerda da régua de tempo para abrir o
menu da Linha do tempo. Ative **Mostrar monitor de áudio** para ver os níveis de
pico estéreo em dB na borda direita da linha do tempo.
