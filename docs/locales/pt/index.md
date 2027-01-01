# Documentação do Shrimply

## Editor

<span id="run-shrimply"></span><span id="create-a-project"></span><span id="open-a-project"></span>
- [Instalação](editor/install.md): instale com Flatpak no [Linux](editor/linux.md), Homebrew no [macOS](editor/macos.md), WinGet no [Windows](editor/windows.md), Obtainium no [Android](editor/android.md), ou experimente a versão experimental [Web](editor/web.md) em [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) (não recomendada para trabalho real).
- [Área de trabalho](editor/index.md): pré-visualização, Inspetor, Bandeja de mídia, escopos sensíveis ao contexto e monitoramento de níveis de áudio.
- [Mídia](editor/media.md): formatos compatíveis, remuxagem de MKV/WebM, clipes do Krita, Ebi e 3D, e legendas.
- <span id="build-a-timeline"></span>[Linha do tempo](editor/timeline.md): faixas, barra de ferramentas, modos de arraste, ajuste à batida, gravação e predefinições de atalhos.
- [Transições](editor/transitions.md): alças superiores, junções de corte, cortes de movimento desvinculados e pré-visualizações de Origem A/B.
- [Modificadores](editor/effects.md): estágios vetoriais e rasterizados, mascaramento, pré-cálculo de cache, quadros-chave e ferramentas de pintura.
- <span id="save-and-export"></span>[Exportar](editor/export.md), [Intercâmbio de linha do tempo](editor/interchange.md), [Integrações](editor/integrations.md) (incluindo [IA local](editor/integrations/local-ai.md) e [Google AI](editor/integrations/google-ai.md)) e [CLI](editor/cli.md).

## Ebi

Ebi (Expression-based Interpreter) é a linguagem do Shrimply para motion
graphics procedural e expressões de propriedades.

- [Início rápido](ebi/quickstart.md) e [Sintaxe](ebi/syntax.md): [Variáveis](ebi/variables.md), [Funções](ebi/functions.md) e [Tipos de dados](ebi/types.md).
- [Layout](ebi/layout.md): contêineres flex, utilitários de estilo, rolagem, [Texto](ebi/layout/text.md), [Código](ebi/code.md) e [Matemática](ebi/layout/tex.md).
- [Cores e gradientes](ebi/graphics.md): mistura perceptual de cores, gradientes lineares, [Materiais e efeitos](ebi/graphics/materials-and-effects.md), [Texturas](ebi/graphics/textures.md) e [Shaders](ebi/graphics/shaders.md).
- [Elementos](ebi/elements.md) e [Gráficos](ebi/charts.md): caminhos, ícones, imagens, vídeo, câmeras 2D e 3D e plotagens.
- [Animação](ebi/animation.md), [Expressões de propriedades](ebi/expressions.md), [CLI do Ebi](ebi/cli.md) e [Configuração do editor](ebi/editor-setup.md).

## Servidores

- [Servidores](servers/index.md): quando executar um servidor de colaboração ou de inferência.
- [Servidor de projetos](servers/project-server.md): projetos compartilhados, histórico de revisões, mídia sincronizada e retransmissão de captura ao vivo.
- [Servidor de computação](servers/compute-server.md): fala, OCR, segmentação SAM 2, rastreamento de câmera 3D e geração de vídeo.

## Projeto

[Contribuir](contributing.md) · [Licenças](licenses.md)
