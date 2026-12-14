# 컴퓨트 서버 개발

Python 3.14 및 `uv`가 필요합니다. 저장소 루트에서 다음을 실행하세요:

```console
$ make dev-compute-server
$ make compute-server-check
```

## Docker 이미지 빌드

```console
$ docker build -t shrimply-compute:local compute-server
```

CUDA 13.0 변형을 빌드하려면 `--build-arg CUDA_VERSION=13.0`을 전달하세요. HTTP/MessagePack API에 대해서는 [작동 방식](index.md)을 참조하세요.
