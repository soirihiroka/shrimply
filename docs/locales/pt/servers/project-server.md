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

1. Abra **Configurações → Servidores → Servidores de projeto**, adicione a URL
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

Colaboradores mantêm cursores de reprodução e seleções independentes. Edições
sem sobreposição são mescladas automaticamente na revisão mais recente; a
edição ativa exige conexão com o servidor.

- Use **Salvar como** para exportar um arquivo `.shrimp` independente e sua
  pasta `.media` adjacente (mova ambos juntos).
- Renderize cenas do [Blender](../editor/integrations/blender.md) e do
  [Manim](../editor/integrations/manim.md) em arquivos de mídia antes de
  adicioná-las a um projeto compartilhado.
- **Configurações → Cache → Limpar** remove mídia baixada localmente e ativos
  remotos do Ebi fixados sem afetar o armazenamento do servidor.

### Histórico de versões pela CLI

Atualize o Shrimply e o servidor de projetos juntos. Enderece um projeto
compartilhado na CLI usando `SERVER_URL#PROJECT_UUID`:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Omita `--dry-run` para publicar a revisão restaurada como o novo head
(`--expected-head` cancela a operação se edições mais recentes tiverem sido
enviadas nesse meio tempo).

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

O contêiner armazena `/data/projects.sqlite` junto com
`/data/projects.sqlite.blobs/`. Para fazer bind-mount de diretórios do host em
vez de um volume nomeado, torne-os graváveis pelo UID/GID `10001` (por exemplo,
`sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) e monte-os em
`/data`. Pare o servidor antes de fazer backup ou mover ambos os caminhos juntos.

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
