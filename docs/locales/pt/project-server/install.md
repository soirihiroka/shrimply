# Instalação do servidor de projetos

## Executar com Docker

Crie `project-server.env` com as credenciais (esta conta acessa todos os projetos no servidor):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Salve `compose.yaml` ao lado de `project-server.env` e inicie-o com `docker compose up -d`:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:dev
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

Isso associa o serviço a `127.0.0.1:27486` para uso local ou atrás de um proxy reverso. Para acesso direto pela rede local com descoberta DNS-SD, substitua `ports` por `network_mode: host` e defina `SHRIMPLY_PROJECT_SERVER_NAME` para que o Docker não informe o ID do contêiner.

## Armazenamento

O servidor armazena `/data/projects.sqlite` (metadados e texto incorporado) ao lado de `/data/projects.sqlite.blobs/` (mídia endereçada por conteúdo, derivada ao anexar `.blobs` ao caminho do banco de dados).

Para montar diretórios do host com bind-mount em vez de um volume nomeado, torne-os graváveis pelo UID/GID `10001` do contêiner (por exemplo, `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) e monte em `/data` (e, opcionalmente, um segundo disco em `/data/projects.sqlite.blobs`). Pare o servidor antes de fazer backup ou mover ambos os caminhos juntos.

## Configuração

### Variáveis de ambiente

| Variável | Obrigatória | Padrão | Descrição |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Sim | — | Nome de usuário para login (não vazio, sem `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Sim | — | Senha para login (não vazia). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | Não | Nome do host | Nome de exibição para `GET /v1`, catálogo e descoberta em rede local (máx. de 80 caracteres). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | Não | Ativada (não loopback) | Defina como `0` para desativar o DNS-SD em rede local (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | Não | Desativado | Caminho do socket Unix de `packaging/project-server-maintenance.py` para reinicialização/atualização remota. |
| `SHRIMPLY_BUILD_GIT_HASH` | Não | — | SHA do commit de 40 caracteres informado por `GET /v1` e `--build-info` (obrigatório para manutenção remota). |

### Argumentos da CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

- `LISTEN_ADDRESS` usa `0.0.0.0:27486` por padrão.
- `DATABASE_PATH` usa `/data/projects.sqlite` por padrão no Docker.
- `--version` e `--build-info` imprimem os metadados de versão/protocolo e encerram.

## Conectar a partir do Shrimply

1. Adicione a URL do servidor (por exemplo, `http://127.0.0.1:27486`) em **Configurações → Servidores → Servidores de projeto** e faça login (ou use `shrimply project login`). Nomes de host simples tentam HTTPS primeiro e depois HTTP na porta `27486`.
2. [Crie ou abra um projeto compartilhado](index.md#shared-projects) a partir do iniciador.

Atrás de um proxy reverso, encerre o HTTPS e encaminhe `GET /v1`, `/shrimply.project.v4.ProjectSignIn/*` e `/shrimply.project.v4.ProjectService/*` sobre HTTP/2 em texto simples (removendo qualquer prefixo de caminho da URL).

## Reinicialização e atualização remotas

Em um host Linux com Docker Compose, execute o gerenciador de manutenção:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Monte `./project-server-maintenance:/maintenance` com bind-mount no contêiner (não o arquivo de socket em si), defina `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` e encaminhe `/shrimply.project.maintenance.v1.ProjectMaintenance/*` se estiver usando um proxy reverso.

| Opção | Padrão | Descrição |
| --- | --- | --- |
| `--compose-file` | Obrigatória | Caminho para `compose.yaml`. |
| `--socket` | Obrigatória | Caminho no host para o socket Unix. |
| `--service` | `shrimply-project-server` | Nome do serviço Compose. |
| `--server-uid` | `10001` | UID do host com permissão para se conectar ao socket. |
| `--pull` | Desativado | Consulta o registro a cada 5 min em busca de atualizações (caso contrário, verifica a imagem local a cada 15 s para reinicializações). |
