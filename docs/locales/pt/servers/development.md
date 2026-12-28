# Desenvolvimento de servidores

Execute ou verifique qualquer um dos servidores a partir da raiz do repositório
pelo `Makefile`, ou compile imagens de contêiner locais com Docker.

## Servidor de projetos

### Executar a partir do código-fonte

Exporte as [credenciais do servidor](project-server.md#run-with-docker-compose)
no seu shell e execute:

```console
$ make dev-project-server
$ make project-server-check
```

`make dev-project-server` vincula-se a `127.0.0.1:27486` (com descoberta LAN
desativada em loopback) e grava dados em `target/project-server-dev.sqlite` e
`target/project-server-dev.sqlite.blobs/`.

### Compilar a imagem Docker

O servidor de projetos possui seu próprio workspace Cargo e lockfile em
`project-server/`. Compile a partir da raiz do repositório:

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

Passar `SHRIMPLY_BUILD_GIT_HASH` preenche `--build-info` e `GET /v1` para que a
[manutenção remota](project-server.md#remote-restart-and-upgrade) possa
verificar compilações preparadas.

## Servidor de computação

### Executar a partir do código-fonte

Exige Python 3.14 e `uv`. A partir da raiz do repositório:

```console
$ make dev-compute-server
$ make compute-server-check
```

### Compilar a imagem Docker

```console
$ docker build --build-context shrimply=. -t shrimply-compute:local compute-server
```

Passe `--build-arg CUDA_VERSION=13.0` para a variante CUDA 13.0.
