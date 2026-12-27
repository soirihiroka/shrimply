# Servidores

O Shrimply edita e exporta localmente sem precisar de servidor. Dois servidores
auto-hospedados opcionais, ambos configurados em **Configurações → Servidores**,
adicionam edição compartilhada e inferência remota em GPU.

| Servidor | Seção de configurações | Finalidade | Porta padrão | Login |
| --- | --- | --- | --- | --- |
| [Servidor de projetos](project-server.md) | Servidores de projeto | Projetos compartilhados, histórico de revisões, mídia sincronizada e retransmissão de captura ao vivo | `27486` | Nome de usuário e senha |
| [Servidor de computação](compute-server.md) | Servidores de inferência | Fala para texto, texto para fala, conversão de voz, OCR na pré-visualização, segmentação SAM 2, rastreamento de câmera 3D e geração de vídeo | `27487` | Nenhum (rede confiável ou proxy) |

## Qual servidor executar

- A edição local individual não precisa de nenhum dos servidores.
- Execute um [Servidor de projetos](project-server.md) para colaborar em linhas
  do tempo compartilhadas, sincronizar mídia entre máquinas ou gerenciar
  revisões de projetos pela [CLI](../editor/cli.md).
- Execute um [Servidor de computação](compute-server.md) em uma máquina Linux
  x86-64 (com GPU NVIDIA para modelos CUDA, ou apenas CPU para os modelos
  compatíveis) e adicione-o em **Configurações → Servidores → Servidores de inferência**.
  Para geração de vídeo e áudio na nuvem sem hospedar um servidor, use uma
  [chave de API do Google AI](../editor/integrations/google-ai.md).

Para compilar ou executar qualquer um dos servidores a partir do código-fonte,
consulte [Desenvolvimento de servidores](development.md).
