# Blender

No desktop, o Shrimply usa uma instalação local do Blender para inspecionar e
renderizar arquivos `.blend` diretamente na linha do tempo. Fontes do Blender
exigem aprovação antes da inspeção ou renderização; consulte
[Confiança na origem](../integrations.md#source-trust).

## Configuração

No macOS, o Shrimply verifica `/Applications/Blender.app/Contents/MacOS/Blender`
por padrão. Para escolher outra instalação (ou configurar o Blender no Linux e
no Windows), abra **Configurações → Integrações**, clique em **Escolher…** em
Blender e selecione o executável do Blender. A versão do Blender selecionada
deve oferecer suporte ao seu arquivo `.blend` (incluindo arquivos `.blend`
compactados).

## Como usar uma cena na linha do tempo

Arraste um arquivo `.blend` para uma faixa de vídeo ou escolha **Adicionar →
Importar mídia…**. Selecione o clipe para escolher sua cena, camada de
visualização, câmera e configurações de pré-visualização no Inspetor.
