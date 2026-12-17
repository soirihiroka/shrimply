# Transições

Intros e outros animam o início ou o fim de um único clipe (inclusive sobre faixas
inferiores ou transparência). Transições de corte conectam dois clipes adjacentes na mesma
faixa.

![Arraste um canto superior para dentro para criar uma intro ou outro. Clique no topo do corte para adicionar uma transição entre clipes.](../img/editor-transitions.svg)

## Alças e gestos na linha do tempo

Mova o ponteiro ao longo da borda superior de um clipe. Uma mira aparece nos
cantos e onde dois clipes se encontram.

1. Arraste para dentro a partir do canto superior esquerdo para uma intro ou do canto superior direito
   para um outro. Arraste a alça para ajustar a duração.
2. Para adicionar uma transição de corte, clique no topo do corte onde dois clipes se tocam.
   Remova primeiro qualquer intro ou outro nesse corte. Em um corte vazio, arraste para a esquerda para
   um outro ou para a direita para uma intro.
3. Arraste qualquer uma das alças externas para redimensionar a transição igualmente nos dois lados
   do corte. Arraste a borda superior entre as alças para mover o corte.
4. Clique na área sombreada abaixo das alças para inspecionar a transição.
   Abra **Origem** no inspetor para reproduzir uma pré-visualização A/B isolada (mostrando cartões A
   e B, reprodução de traços, morphing de texto ou medidores de áudio A/B).
5. Para remover uma transição, arraste sua alça de volta até a borda do clipe ou o corte
   até que a duração chegue a zero. Não pressione <kbd>Delete</kbd>,
   <kbd>Backspace</kbd> nem <kbd>D</kbd> com uma transição selecionada, pois
   os atalhos de exclusão removem o próprio clipe.

## Cortes de movimento vinculados e desvinculados

Seis transições visuais de corte (Chicote panorâmico, Zoom brusco, Giro, Empurrão com quique, Virar e
Glitch) são predefinições de movimento que exibem a opção **Vinculado** no inspetor:

- Quando Vinculado está ativado (padrão), os clipes de saída e de entrada compartilham
  movimento e curvas combinados.
- Desative Vinculado para dar aos clipes de saída e de entrada diferentes predefinições
  e curvas de movimento (por exemplo, girar o clipe de saída enquanto
  o clipe de entrada chega quicando).
- Enquanto Vinculado está desativado, os menus Saída e Entrada listam apenas essas seis
  predefinições de movimento. Ative Vinculado novamente para voltar a mesclagens padrão como
  Dissolução cruzada ou Varredura.

## Intros e outros visuais

Intros e outros estão disponíveis em todos os clipes visuais, exceto itens 3D (`OBJ` e
Gaussian Splatting), legendas e comentários. Cada extremidade de um clipe mantém suas
próprias configurações.

| Clipes | Tipos disponíveis | Notas |
| --- | --- | --- |
| Todos os clipes visuais | Esmaecer, Deslizar, Deslizar + Esmaecer, Chicote, Queda, Subida, Pop, Zoom + Desfoque, Ligar TV / Desligar TV, Virar, Glitch, Varredura, Íris, Varredura relógio, Zoom, Giro, Desfoque, Pixelizar, Dissolver, Dobra triangular, Origami, Varredura de rastros, Grade | Pop e Queda adicionam mola ou quique; Chicote adiciona desfoque direcional; Zoom + Desfoque escolhe um ponto de foco; Grade revela com círculos, quadrados, losangos ou hexágonos (defina Intensidade de direção como 0% para animar todas as células juntas). |
| Clipes de texto | Morph | Anima letra por letra ou palavra por palavra. |
| Clipes Paint | Desenho | Reproduz os traços com opções de sobreposição, temporização por comprimento e revelação do preenchimento. |
| Clipes vetoriais (Texto, Forma, Paint, SVG, Imagem vetorizada) | Escrever / Apagar escrita, Criar, Montagem de facetas, Coalescer, Corrente de contorno, Refração suave, Resolução morfológica, Preenchimento vivo, Difusão reversa / Difusão | Escolha a ordenação Sequencial ou Simultânea entre os caminhos. |

## Transições de corte e fades de áudio

| Categoria | Tipos |
| --- | --- |
| Visual: padrão | Dissolução cruzada, Esmaecer por cor, Varredura, Morph, Íris, Varredura relógio, Dissolver, Deslizar, Empurrar, Zoom |
| Visual: predefinições de movimento | Chicote panorâmico (direção, desfoque de movimento), Zoom brusco (intensidade), Giro (rotação), Empurrão com quique (direção), Virar (perspectiva), Glitch (intensidade) |
| Áudio: intro e outro | Fade com curva de interpolação selecionável |
| Áudio: transição de corte | Potência igual ou Linear |
