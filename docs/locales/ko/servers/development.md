# 서버 개발

저장소 루트에서 `Makefile`을 통해 두 서버 중 하나를 실행하거나 린트하고,
Docker로 로컬 컨테이너 이미지를 빌드할 수 있습니다.

## 프로젝트 서버

### 소스에서 실행

셸에 [서버 자격 증명](project-server.md#run-with-docker-compose)을 내보낸 뒤
실행하세요.

```console
$ make dev-project-server
$ make project-server-check
```

`make dev-project-server`는 `127.0.0.1:27486`에 바인딩되며(루프백에서는 LAN
검색 비활성화) `target/project-server-dev.sqlite`와
`target/project-server-dev.sqlite.blobs/`에 데이터를 기록합니다.

### Docker 이미지 빌드

프로젝트 서버는 `project-server/` 아래에 별도의 Cargo 워크스페이스와 잠금
파일을 가지고 있습니다. 저장소 루트에서 빌드하세요.

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

`SHRIMPLY_BUILD_GIT_HASH`를 전달하면 `--build-info`와 `GET /v1`에 값이 채워져
[원격 유지 관리](project-server.md#remote-restart-and-upgrade)가 스테이징된
빌드를 검증할 수 있습니다.

## 컴퓨트 서버

### 소스에서 실행

Python 3.14와 `uv`가 필요합니다. 저장소 루트에서 실행하세요.

```console
$ make dev-compute-server
$ make compute-server-check
```

### Docker 이미지 빌드

```console
$ docker build --build-context shrimply=. -t shrimply-compute:local compute-server
```

CUDA 13.0 변형을 빌드하려면 `--build-arg CUDA_VERSION=13.0`을 전달하세요.
