# Integrações

Configure aplicativos externos, backends de IA, decodificadores de câmera RAW e completações de código em **Configurações → Integrações** (para instalar `shrimply` e `ebi` no seu `PATH`, consulte [CLI](cli.md)):

- [Colar links de mídia](media.md#pasting-media-links) permite importar do YouTube e do X com yt-dlp, ou importar um link direto de arquivo do Pixabay.
- [Blender](integrations/blender.md): renderize cenas `.blend` diretamente em faixas de vídeo e escolha cenas, camadas de visualização e câmeras no Inspetor (apenas projetos locais de desktop; incompatível com o [Project Server](../servers/project-server.md)).
- [Manim](integrations/manim.md): execute cenas Python do ManimGL na linha do tempo e exponha parâmetros como controles do Inspetor (apenas projetos locais de desktop; incompatível com o [Project Server](../servers/project-server.md)).
- [Codecs não livres](integrations/nonfree-codecs.md): decodifique clipes RED R3D (`.r3d`) e Blackmagic RAW (`.braw`) no desktop.
- [IA local](integrations/local-ai.md): transcrição e síntese de fala, conversão de voz, geração de vídeo e áudio, segmentação SAM 2, rastreamento de câmera 3D e OCR de pré-visualização por meio de um [Servidor de inferência](../servers/compute-server.md) auto-hospedado.
- [Google AI](integrations/google-ai.md): geração de vídeo e áudio na nuvem usando uma chave de API do Google AI.
- [GitHub Copilot](integrations/copilot.md): completações em linha para [expressões de propriedade](../ebi/expressions.md) e arquivos `.ebi` no editor de código-fonte.

## Confiança na origem

Arquivos do Blender e do Manim executam código com a sua conta de usuário, por
isso o Shrimply solicita aprovação antes de inspecionar ou renderizar um caminho
não confiável:

- **Confiar em N arquivos** aprova esses caminhos de arquivo exatos em edições futuras.
- **Confiar em N pastas** aprova tudo o que estiver dentro dessas pastas, incluindo arquivos recém-criados.

As aprovações são armazenadas em **Configurações → Confiança** (Fontes
confiáveis), não dentro dos arquivos de projeto `.shrimplydb`; mover um arquivo para
fora de um caminho confiável exibe o aviso novamente. A confiança se aplica a
tudo o que o arquivo importar ou executar. Isto não é um sandbox, portanto
aprove apenas arquivos que você controla ou em que confia.

Cenas do [Ebi](../ebi/quickstart.md) (`.ebi`) são executadas dentro do
interpretador limitado do Ebi, sem executar programas externos.
