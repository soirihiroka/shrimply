# Área de trabalho

Crie um projeto, defina as dimensões da tela e a taxa de quadros e trabalhe em
quatro painéis: o Inspetor à esquerda, a Pré-visualização no centro, os
Osciloscópios (Scopes) à direita e a Linha do tempo na parte inferior.

![Área de trabalho do Shrimply com o menu da Linha do tempo à esquerda da régua de tempo e o Monitor de áudio à direita](../img/editor-workspace-scopes.svg)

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

Scopes é o painel de análise à direita, separado do Inspetor. Focar um clipe
muda o Scopes automaticamente para a visualização padrão daquele tipo de clipe,
e o menu superior permite escolher outro modo a qualquer momento:

| Clipe em foco | Modo padrão | Modos disponíveis no menu suspenso |
| --- | --- | --- |
| Clipe de vídeo ou sem seleção | Forma de onda | Forma de onda e RGB Parade (escopos de cor em GPU ao vivo do quadro composto). |
| Clipe de áudio | Espectrograma | Espectrograma, Espectro de frequência, Forma de onda estéreo (Esquerda e Direita), Forma de onda e RGB Parade. |
| Clipe do Ebi | Árvore de elementos Ebi | Árvore de elementos ao vivo na parte superior e propriedades calculadas de estilo/layout abaixo, com um botão seletor de elementos na tela (além de Forma de onda e RGB Parade). |

### Medidor de nível de áudio ao vivo

Clique com o botão direito no cabeçalho à esquerda da régua de tempo para abrir o
menu da Linha do tempo. Ative **Mostrar monitor de áudio** para ver os níveis de
pico estéreo em dB na borda direita da linha do tempo.
