# Servidor de projetos

Hospede projetos compartilhados do Shrimply, histórico de revisões, mídia
sincronizada e sessões de captura ao vivo em uma máquina local ou remota (porta
padrão `27486`).

## Executar com Docker Compose

Crie `project-server.env` com as credenciais (esta conta acessa todos os
projetos no servidor):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Salve `compose.yaml` ao lado de `project-server.env` e inicie o contêiner com
`docker compose up -d`:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:tumbleweed
    restart: unless-stopped
    env_file:
      - project-server.env
    ports:
      - "127.0.0.1:27486:27486"
    volumes:
      - shrimply-projects:/data

volumes:
  shrimply-projects:
```

Isso vincula o servidor a `127.0.0.1:27486` para acesso local ou via proxy
reverso. Para acesso direto na rede local (LAN) com descoberta DNS-SD
automática, substitua `ports` por `network_mode: host` e defina
`SHRIMPLY_PROJECT_SERVER_NAME` para que o Docker não anuncie o ID do contêiner.

## Conectar o Shrimply

1. Abra **Configurações → Servidores → Servidores de projetos**, adicione a URL
   do servidor (como `http://127.0.0.1:27486`) e faça login, ou execute
   `shrimply project login` pela [CLI](../editor/cli.md). Nomes de host sem
   esquema tentam HTTPS primeiro e depois HTTP na porta `27486`.
2. Escolha o servidor em **Local** ao criar um novo projeto, ou abra um projeto
   compartilhado existente pelo inicializador.

Atrás de um proxy reverso, encerre o HTTPS e encaminhe `GET /v1`,
`/shrimply.project.v4.ProjectSignIn/*` e
`/shrimply.project.v4.ProjectService/*` em HTTP/2 sem criptografia, removendo
qualquer prefixo de caminho da URL.

## Projetos compartilhados e histórico de versões

Bancos de dados de desktop e projetos compartilhados usam o mesmo gráfico de histórico. Abra **Configurações do projeto → Histórico** no editor ou **Propriedades → Histórico** no inicializador. O gráfico mostra todas as ramificações, com a revisão mais recente primeiro. Cada ponto é uma revisão. Siga uma linha colorida para baixo para ver onde uma ramificação começou. **HEAD** marca a ramificação aberta e uma estrela marca a ramificação padrão.

Selecione uma revisão para ver sua descrição e as alterações desde seu pai abaixo do gráfico. Cada propriedade editada mostra os valores antigo e novo juntos, por exemplo **Largura da tela** 1920 → 1080. Selecione uma ramificação ou ponto de verificação na barra lateral para ir até ele. Clique com o botão direito em uma linha ou abra o menu **⋮** para trabalhar com essa revisão. **Comparar a partir daqui** usa a revisão selecionada como ponto de partida até que você pare de comparar.

Use as setas para expandir ou recolher edições. Um ponto de bifurcação permanece visível mesmo quando seu grupo está recolhido. O gráfico mostra edições herdadas uma única vez, na ramificação onde foram feitas.

- **Pré-visualização** abre uma cópia somente leitura em uma janela de desktop separada.
- **Mudar para esta versão** abre uma cópia editável de qualquer revisão. A primeira alteração que você salvar cria uma ramificação nessa revisão. Fechar sem editar não deixa nenhuma nova ramificação.
- Selecione uma revisão para abrir sua ramificação, renomeá-la ou **Tornar padrão**. Alterar o padrão afeta aberturas futuras. Editores que já estão trabalhando em uma ramificação permanecem nela.
- **Criar ponto de verificação…** dá a uma revisão um título e uma descrição opcional. Um ponto de verificação agrupa todas as edições desde o ponto de verificação anterior, incluindo o trabalho de colaboradores. Edições posteriores formam um grupo na ponta da ramificação. Expanda qualquer grupo para comparar, fazer check-out ou criar um ponto de verificação em uma edição individual. A expansão é local à sua visualização.
- Um ponto de verificação aparece em todas as ramificações que incluem sua revisão. Por exemplo, adicionar um ponto de verificação na revisão 20 entre pontos de verificação nas revisões 10 e 30 divide o grupo em 11–20 e 21–30 em um histórico linear. Removê-lo reúne os grupos novamente. Todas as revisões permanecem disponíveis.

Colaboradores em uma mesma ramificação mantêm indicadores de reprodução e seleções independentes. O Shrimply aplica automaticamente edições compatíveis à revisão mais recente. Se edições simultâneas entrarem em conflito, **Salvar como nova ramificação** preserva seu rascunho em uma ramificação separada e a abre. **Recarregar ramificação** pede confirmação antes de substituir seu rascunho pela versão compartilhada. A edição ativa requer uma conexão com o servidor. Cada revisão tem no máximo um pai. Não há mesclagem entre ramificações.

- **Salvar como…** salva a revisão compartilhada atual como um novo projeto local `.shrimplydb` ou um instantâneo `.shrimp`. O histórico do servidor permanece no servidor. Mantenha a pasta `.media` adjacente junto com o arquivo salvo.
- Cenas do [Blender](../editor/integrations/blender.md) e do [Manim](../editor/integrations/manim.md) têm suporte apenas em projetos locais de desktop — elas executam ferramentas locais externas e dependem de importações locais ou ativos externos que não são empacotados no servidor. Renderize-as em arquivos de mídia antes de adicioná-las a um projeto compartilhado.
- **Configurações → Cache → Limpar** remove mídias baixadas localmente e ativos remotos do Ebi fixados sem afetar o armazenamento do servidor.

### Histórico de versões pela CLI

Atualize o Shrimply e o servidor de projetos juntos. Enderece um projeto compartilhado na CLI com `SERVER_URL#PROJECT_UUID` para seguir sua ramificação padrão atual.

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history branches
shrimply --project "$shared_project" project history list --grouped
shrimply --project "$shared_project" project history checkout --revision 8
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history checkpoint --revision 12 --name 'Review cut' --description 'Trimmed the opening scene'
shrimply --project "$shared_project" --dry-run project history remove-checkpoint --revision 12
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Use o `target` retornado por `checkout` ou `branches` como o próximo argumento `--project` para permanecer nessa ramificação. Um check-out cria um novo destino a cada vez. Reutilize o mesmo destino para continuar editando-o. Use `project history rename-branch --branch UUID --name NAME` e `project history make-default --branch UUID` com o ID da ramificação obtido de `branches`. Omita `--grouped` para listar todas as edições.

Omita `--dry-run` em `restore` para publicar a revisão restaurada como um novo head (`--expected-head` aborta se edições mais recentes tiverem chegado nesse meio tempo).

### Arquivos de texto incorporados ao projeto

Projetos podem incorporar scripts e dados de texto em caminhos que diferenciam
maiúsculas de minúsculas:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Scripts Ebi incorporados resolvem importações relativas dentro da árvore de
arquivos do projeto, e ativos HTTP remotos obtidos por um script Ebi
compartilhado ficam fixados no servidor para todos os colaboradores.

## Armazenamento, configuração e atualizações

O contêiner armazena `/data/projects.sqlite` ao lado de `/data/projects.sqlite.blobs/`. Para montar diretórios do host com bind-mount em vez de um volume nomeado, torne-os graváveis pelo UID/GID `10001` (por exemplo, `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) e monte em `/data`. Pare o servidor antes de fazer backup ou mover ambos os caminhos juntos.

Atualize o editor e o servidor juntos para o protocolo de projeto 7. Faça backup de ambos os caminhos antes da primeira inicialização. A atualização coloca as revisões existentes em **Main**, preserva seus IDs e transforma os nomes de versão existentes em pontos de verificação. Para reverter, restaure o banco de dados e os blobs pré-atualização juntos.

### Variáveis de ambiente e CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

`LISTEN_ADDRESS` usa por padrão `0.0.0.0:27486`; `DATABASE_PATH` usa por padrão
`/data/projects.sqlite` no Docker (`--version` e `--build-info` imprimem
metadados de versão e encerram).

| Variável | Obrigatória | Padrão | Descrição |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Sim | Nenhum | Nome de usuário de login (não vazio, sem `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Sim | Nenhum | Senha de login (não vazia). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | Não | Nome do host | Nome de exibição no catálogo e na descoberta LAN (máx. 80 caracteres). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | Não | Ativado (não loopback) | Defina `0` para desativar DNS-SD em LAN (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | Não | Desativado | Caminho do socket Unix de `packaging/project-server-maintenance.py` para reinício/atualização remotos. |
| `SHRIMPLY_BUILD_GIT_HASH` | Não | Nenhum | SHA de commit de 40 caracteres exigido para verificar a manutenção remota. |

### Reinício e atualização remotos

Em um host Linux com Docker Compose, execute o gerenciador de manutenção ao
lado do Compose:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Faça bind-mount de `./project-server-maintenance:/maintenance` no contêiner
(monte o diretório, não o arquivo do socket em si), defina
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` e
encaminhe `/shrimply.project.maintenance.v1.ProjectMaintenance/*` se usar um
proxy reverso.

| Opção | Padrão | Descrição |
| --- | --- | --- |
| `--compose-file` | Obrigatória | Caminho para `compose.yaml`. |
| `--socket` | Obrigatória | Caminho no host para o socket Unix. |
| `--service` | `shrimply-project-server` | Nome do serviço Compose. |
| `--server-uid` | `10001` | UID do host autorizado a se conectar ao socket. |
| `--pull` | Desativado | Consulta o registro a cada 5 min por atualizações (caso contrário verifica a imagem local a cada 15 s para reinícios). |
