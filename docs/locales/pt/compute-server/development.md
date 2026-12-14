# Desenvolvimento do servidor de computação

Requer Python 3.14 e `uv`. A partir da raiz do repositório:

```console
$ make dev-compute-server
$ make compute-server-check
```

## Compilar a imagem Docker

```console
$ docker build -t shrimply-compute:local compute-server
```

Passe `--build-arg CUDA_VERSION=13.0` para a variante CUDA 13.0. Consulte [Como funciona](index.md) para a API HTTP/MessagePack.
