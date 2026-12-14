# コンピュートサーバーの開発

Python 3.14 と `uv` が必要です。リポジトリのルートから次を実行します。

```console
$ make dev-compute-server
$ make compute-server-check
```

## Docker イメージのビルド

```console
$ docker build -t shrimply-compute:local compute-server
```

CUDA 13.0 版には `--build-arg CUDA_VERSION=13.0` を指定します。HTTP/MessagePack API については、[仕組み](index.md)を参照してください。
