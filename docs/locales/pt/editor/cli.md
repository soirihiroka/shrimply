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

Ambos os comandos retornam um `target` que você pode passar para `--project` ou definir via `SHRIMPLY_PROJECT` (um caminho `.shrimplydb` local ou `SERVER_URL#PROJECT_UUID`). Defina `SHRIMPLY_CLIP` como um UUID de clipe de `clips list` para evitar repetir o destino do clipe. Flags explícitas substituem os padrões de ambiente.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

Para um novo projeto de desktop, escolha um caminho de banco de dados não utilizado. Abra um instantâneo `.shrimp` existente para importar uma nova cópia. Omita `--destination` para usar um nome de arquivo não utilizado ao lado do instantâneo.

```console
$ shrimply --project demo.shrimplydb project create --name Demo
$ shrimply --project demo.shrimplydb project export --destination demo.shrimp
$ shrimply --project demo.shrimp project open --destination review.shrimplydb
$ shrimply --project review.shrimplydb project history list --grouped
$ shrimply --project review.shrimplydb project history checkout --revision 0
```

Use o `target` retornado como o próximo argumento `--project` para editar esse check-out. Um caminho de banco de dados simples segue a ramificação padrão. Projetos locais e compartilhados usam os mesmos [comandos de histórico](../servers/project-server.md#cli-version-history).

## Renderizar um projeto

Renderize um projeto `.shrimplydb` sem abrir o editor (se houver uma sessão ativa, a renderização usa seu instantâneo atual):

```console
$ shrimply render --project project.shrimplydb -o video.mp4
$ shrimply render --help
```

Importe [linhas do tempo externas](interchange.md) e salve-as como `.shrimplydb` no editor primeiro. Fontes do Blender e do Manim já devem estar aprovadas em **Configurações → Fontes confiáveis**.

## Avaliar desempenho de reprodução

- `shrimply player performance --project project.shrimplydb` lê os tempos de média móvel/P95/P99 (em nanossegundos) de uma sessão aberta do editor.
- `shrimply player benchmark --project project.shrimplydb --frames 120` mede apenas o worker de pré-visualização. Ele relata taxa de transferência, latências e criação de perfil por estágio. Adicione `--replays 1` para uma primeira reprodução e uma repetição na taxa de quadros do projeto antes das passagens de taxa de transferência. Use `--preview-extent '[1280,720]'` para definir os limites de pré-visualização do worker.
- `shrimply player benchmark --project project.shrimplydb --editor --frames 120 --replays 1` abre uma janela separada do editor, reproduz os primeiros 120 quadros duas vezes e, em seguida, fecha a janela e relata o resultado. O editor usa seu tamanho real de pré-visualização.

Ambos os modos de benchmark leem o projeto salvo. Use `--dry-run` para validar a solicitação sem iniciar a reprodução e `--if-revision REVISION` para exigir uma revisão de conteúdo específica.

Mantenha a janela de benchmark visível e deixe o transporte e o tamanho da janela inalterados. O modo editor requer um banco de dados local ou um projeto compartilhado. O editor reproduz com suas configurações usuais de áudio, linha do tempo e pré-visualização. Uma execução relata os limites de pré-visualização solicitados em pixels e as dimensões de textura de cada imagem apresentada. A renderização de pré-visualização sem limites tem uma extensão nula.

Cada entrada em `presentations` corresponde a um quadro agendado do projeto. Ela registra os tempos de solicitação, conclusão do worker e apresentação na janela em relação ao início da reprodução. Apresentação significa que o editor enviou o buffer da janela ao compositor. Isso não mede a varredura física da tela.

- `latency_ns` mede desde o limite do quadro agendado no relógio de reprodução até a apresentação, com a duração real da solicitação como limite inferior.
- `missed_frames` inclui quadros atrasados, pulados e não apresentados. `max_consecutive_misses` fornece a maior sequência.
- `p95_ns` classifica toda a passagem. Uma apresentação ausente é classificada após todas as latências medidas. Se isso colocar o 95º percentil entre quadros ausentes, o resultado será nulo.
- `p95_delivery_interval_ns` mede os intervalos entre imagens apresentadas sucessivas. As linhas de tempo em `profile` cobrem apenas as amostras mais recentes.
