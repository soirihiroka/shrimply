# Desenvolvimento do servidor de projetos

## Executar a partir do código-fonte

Exporte as [credenciais do servidor](install.md#run-with-docker) no seu shell e
execute isto a partir da raiz do repositório.

```console
$ make dev-project-server
```

O servidor escuta em `127.0.0.1:27486` (com a descoberta em rede local
desativada no loopback) e armazena dados em `target/project-server-dev.sqlite` e
`target/project-server-dev.sqlite.blobs/`. Use um volume de armazenamento novo
para projetos do protocolo 6. Execute `make project-server-check` para executar o
linter no servidor Rust.

## Compilar a imagem Docker

Compile o contêiner a partir da raiz do repositório. O servidor usa seu próprio
workspace e arquivo de trava do Cargo em `project-server/`.

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

Passar `SHRIMPLY_BUILD_GIT_HASH` preenche `--build-info` e `GET /v1` para que a
manutenção remota possa verificar a compilação preparada. Use
`shrimply-project:local` como a imagem no seu
[arquivo Compose ou comando Docker](install.md#run-with-docker).
