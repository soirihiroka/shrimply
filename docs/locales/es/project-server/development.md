# Desarrollo del servidor de proyectos

## Ejecutar desde el código fuente

Exporta las [credenciales del servidor](install.md#run-with-docker) en tu shell y ejecuta
esto desde la raíz del repositorio.

```console
$ make dev-project-server
```

El servidor se vincula a `127.0.0.1:27486` (con el descubrimiento LAN desactivado en loopback)
y almacena los datos en `target/project-server-dev.sqlite` y
`target/project-server-dev.sqlite.blobs/`. Usa un volumen de almacenamiento nuevo para
proyectos del protocolo 6. Ejecuta `make project-server-check` para analizar el servidor en Rust con el linter.

## Compilar la imagen de Docker

Compila el contenedor desde la raíz del repositorio. El servidor utiliza su propio espacio
de trabajo de Cargo y archivo de bloqueo en `project-server/`.

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

Pasar `SHRIMPLY_BUILD_GIT_HASH` rellena `--build-info` y `GET /v1` para que
el mantenimiento remoto pueda verificar la compilación preparada. Usa `shrimply-project:local` como
imagen en tu [archivo Compose o comando de Docker](install.md#run-with-docker).
