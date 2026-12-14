# Desarrollo del servidor de cómputo

Requiere Python 3.14 y `uv`. Desde la raíz del repositorio:

```console
$ make dev-compute-server
$ make compute-server-check
```

## Construir la imagen de Docker

```console
$ docker build -t shrimply-compute:local compute-server
```

Pasa `--build-arg CUDA_VERSION=13.0` para la variante de CUDA 13.0. Consulta [Cómo funciona](index.md) para ver la API HTTP/MessagePack.
