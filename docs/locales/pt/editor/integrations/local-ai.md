# IA local

O Shrimply funciona localmente sem nenhum serviço de IA ativado. Ferramentas
opcionais de fala, geração, segmentação, rastreamento de câmera e OCR são
executadas em um [Servidor de computação](../../servers/compute-server.md)
auto-hospedado. Para geração de vídeo e áudio na nuvem sem hospedar um servidor
de GPU, consulte [Google AI](google-ai.md).

## Conectar um Servidor de Inferência

Execute um [Servidor de computação](../../servers/compute-server.md) e adicione
a URL dele (como `http://127.0.0.1:27487`) em **Configurações → Servidores → Servidores de inferência**; em seguida, selecione o dispositivo ativo em
**Computação**.

## Fala e voz

| Ferramenta | Como usar | Backend |
| --- | --- | --- |
| Transcrever | Clique com o botão direito em um clipe de áudio ou em uma faixa de áudio na linha do tempo e escolha **Transcrever** para gerar [legendas](../media.md#captions) temporizadas. | Servidor de Inferência (CUDA ou CPU) |
| Texto para Fala | Em uma faixa de áudio, escolha **Adicionar → Adicionar clipe… → Texto para fala**, selecione um modelo e um clipe de referência opcional em Efeito e clique em **Gerar**. | Servidor de Inferência (CUDA ou CPU) |
| Gerar Fala | Selecione clipes de legenda (ou clique com o botão direito em uma faixa de legendas) e escolha **Gerar fala** para sintetizar áudio compatível com a duração de cada legenda. | Servidor de Inferência (CUDA ou CPU) |
| Alterar Voz | Adicione o [modificador](../effects.md#modifier-catalog) de áudio Alterar Voz a um clipe de áudio e selecione um modelo de voz Pneuma. | Servidor de Inferência (CUDA ou CPU) |

## Geração de vídeo e áudio

Em uma faixa de vídeo ou áudio, escolha **Adicionar → Adicionar clipe… → Geração de vídeo** ou **Geração de Áudio**. Escolha um modelo de Servidor de Inferência
(CUDA) na aba Efeito do Inspetor, informe o prompt e os clipes de mídia de
referência desejados e clique em **Gerar** (**Regenerar** substitui o clipe
gerado).

## Segmentação, rastreamento e OCR

| Ferramenta | Como usar | Backend |
| --- | --- | --- |
| Segment Anything 2 | Adicione o [modificador](../effects.md#three-ways-to-mask) raster Segment Anything 2 (ou Preenchimento Transparente), posicione pontos de primeiro plano/fundo ou uma caixa na tela de pré-visualização e clique em **Analisar**. | Servidor de Inferência (CUDA ou CPU) |
| Rastreamento de Câmera 3D | Em uma [Cena 3D, arquivo `.obj` ou clipe Gaussian Splatting](../media.md#3d-content), altere **Origem da câmera** de Personalizada para uma faixa visual, escolha COLMAP ou VGGT-SLAM e clique em **Analisar**. | Servidor de Inferência (COLMAP: CUDA/CPU; VGGT-SLAM: CUDA) |
| Seleção de Texto na Pré-visualização | Pause a reprodução, clique em Seleção de Texto na [barra esquerda da Pré-visualização](../index.md#preview-tool-rail) e arraste sobre o texto no quadro de vídeo para copiá-lo (<kbd>Ctrl+C</kbd> / <kbd>⌘C</kbd>). | Servidor de Inferência (CUDA ou CPU) |
