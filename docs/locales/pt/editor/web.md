# Web (Experimental)

O editor web é experimental e não é recomendado para trabalho real. Use uma compilação nativa para projetos reais.

## Requisitos

- Um navegador de desktop com WebGPU, WebCodecs e aceleração de hardware ativados (como Chrome ou Edge).

## Abrir no navegador

Abra [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) (Tumbleweed) ou [dev.shrimply.pages.dev/editor](https://dev.shrimply.pages.dev/editor/) (Dev) para experimentar o Shrimply no navegador sem instalar nada.

Para preferir uma GPU dedicada ou integrada em um sistema com várias GPUs, abra **Configurações → Desempenho**, altere a preferência de energia do WebGPU (Alto desempenho, Padrão do navegador ou Baixo consumo) e recarregue a aba.

## Salvar projetos

- **Este navegador** (padrão) mantém os projetos no perfil atual do seu navegador para que você possa reabri-los em visitas futuras. Limpar os dados do site remove os projetos salvos no navegador.
- **Arquivo local** lê e grava um arquivo `.shrimp` em disco nos navegadores que oferecem suporte a acesso nativo a arquivos.
- **Servidor de projetos** abre projetos compartilhados quando conectado a um [Servidor de projetos](../servers/project-server.md) em **Configurações → Servidores → Servidores de projetos**.

Escolha **Salvar como** para baixar uma cópia de backup `.shrimp` em disco e mantenha seus arquivos de mídia originais para poder revinculá-los caso troque de navegador ou computador.

## Recursos exclusivos para desktop

- Ferramentas de processos externos ([Blender](integrations/blender.md), [Manim](integrations/manim.md), [Codecs não livres](integrations/nonfree-codecs.md), [GitHub Copilot](integrations/copilot.md), [CLI](cli.md) e **Remover silêncios**) exigem uma instalação para desktop.
- Os codificadores de vídeo WebCodecs do navegador não exportam faixas de vídeo transparentes (use GIF ou APNG para transparência ou exporte no desktop).
