# Google AI

Conecte uma chave de API do Google AI para executar clipes de Geração de Vídeo e
Geração de Áudio na nuvem sem hospedar um
[Servidor de computação](../../servers/compute-server.md) local. Para fala,
segmentação, rastreamento de câmera 3D, OCR e geração local auto-hospedados,
consulte [IA local](local-ai.md).

## Configurar uma chave de API

Abra **Configurações → Integrações → Google AI** e cole uma chave de API do
Google AI, ou defina a variável de ambiente `GEMINI_API_KEY` antes de iniciar o
Shrimply. Depois que uma chave é configurada, o Shrimply consulta
automaticamente os modelos disponíveis de geração de vídeo e áudio do Google AI.

## Geração de vídeo e áudio

Em uma faixa de vídeo ou áudio, escolha **Adicionar → Adicionar clipe… → Geração de vídeo** ou **Geração de Áudio**. Escolha um modelo do Google AI na aba Efeito
do Inspetor, informe o prompt e os clipes de mídia de referência desejados e
clique em **Gerar** (**Regenerar** substitui o clipe gerado).
