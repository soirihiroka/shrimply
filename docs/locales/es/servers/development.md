# Desarrollo de servidores

Ejecuta o analiza cualquiera de los dos servidores desde la raíz del repositorio
mediante el `Makefile`, o compila imágenes de contenedor locales con Docker.

## Servidor de proyectos

### Ejecutar desde el código fuente

Exporta las [credenciales del servidor](project-server.md#run-with-docker-compose)
en tu shell y ejecuta:

```console
$ make dev-project-server
$ make project-server-check
```

`make dev-project-server` escucha en `127.0.0.1:27486` (con el descubrimiento
LAN desactivado en loopback) y escribe los datos en
`target/project-server-dev.sqlite` y `target/project-server-dev.sqlite.blobs/`.

### Compilar la imagen de Docker

El servidor de proyectos tiene su propio espacio de trabajo de Cargo y archivo
de bloqueo en `project-server/`. Compila desde la raíz del repositorio:

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

Pasar `SHRIMPLY_BUILD_GIT_HASH` rellena `--build-info` y `GET /v1` para que el
[mantenimiento remoto](project-server.md#remote-restart-and-upgrade) pueda
verificar compilaciones preparadas.

## Servidor de cómputo

### Ejecutar desde el código fuente

Requiere Python 3.14 y `uv`. Desde la raíz del repositorio:

```console
$ make dev-compute-server
$ make compute-server-check
```

### Compilar la imagen de Docker

```console
$ docker build --build-context shrimply=. -t shrimply-compute:local compute-server
```

Pasa `--build-arg CUDA_VERSION=13.0` para la variante CUDA 13.0.
