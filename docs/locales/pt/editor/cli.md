# CLI

No desktop, escolha **Instalar** em **Configurações → Integrações → Linha de comando** para adicionar `shrimply` e `ebi` ao seu `PATH` (reabra o terminal em seguida). O link `ebi` executa a [CLI do Ebi](../ebi/cli.md) através do mesmo executável.

## Encontrar um comando

```console
$ shrimply --help
$ shrimply cli search "trim a clip"
$ shrimply clips trim --help
$ shrimply schema clips trim
```

Use `--project PATH` para selecionar um projeto e `--dry-run` para pré-visualizar edições suportadas.

## Projetos e sessões ativas

```console
$ shrimply project list --server http://localhost:27486 --query "Demo"
$ shrimply project sessions list
```

Ambos os comandos retornam um `target` que você pode passar para `--project` ou definir via `SHRIMPLY_PROJECT` (um caminho `.shrimp` local ou `SERVER_URL#PROJECT_UUID`). Defina `SHRIMPLY_CLIP` com um UUID de clipe de `clips list` para evitar repetir o alvo do clipe. Flags explícitas substituem os padrões de ambiente.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

## Renderizar um projeto

Renderize um projeto `.shrimp` sem abrir o editor (se houver uma sessão ativa, a renderização usa o instantâneo atual dela):

```console
$ shrimply render --project project.shrimp -o video.mp4
$ shrimply render --help
```

Importe [linhas do tempo externas](interchange.md) e salve-as como `.shrimp` no editor primeiro. Fontes do Blender e do Manim já devem estar aprovadas em **Configurações → Fontes confiáveis**.

## Avaliar desempenho de reprodução

- `shrimply player performance --project project.shrimp` lê os tempos médios móveis/P95/P99 (em nanossegundos) de uma sessão aberta do editor.
- `shrimply player benchmark --project project.shrimp --frames 120` executa passagens frias e quentes sem interface gráfica (*headless*) no worker de pré-visualização nativo e relata taxa de transferência, latências e criação de perfil por estágio.
