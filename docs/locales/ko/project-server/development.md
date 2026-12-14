# 프로젝트 서버 개발

## 소스에서 실행

셸에서 [서버 자격 증명](install.md#run-with-docker)을 환경 변수로 설정(`export`)하고 저장소 루트에서 다음을 실행하세요.

```console
$ make dev-project-server
```

서버는 `127.0.0.1:27486`에 바인딩되며(루프백에서는 LAN 검색이 비활성화됨), 데이터를 `target/project-server-dev.sqlite`와 `target/project-server-dev.sqlite.blobs/`에 저장합니다. 프로토콜 6 프로젝트에는 새 스토리지 볼륨을 사용하세요. Rust 서버를 린트하려면 `make project-server-check`를 실행하세요.

## Docker 이미지 빌드

저장소 루트에서 컨테이너를 빌드하세요. 서버는 `project-server/` 아래에 자체 Cargo 워크스페이스와 잠금 파일(lockfile)을 사용합니다.

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

`SHRIMPLY_BUILD_GIT_HASH`를 전달하면 `--build-info`와 `GET /v1`에 해당 값이 채워져 원격 유지보수 기능이 스테이징된 빌드를 확인할 수 있습니다. [Compose 파일 또는 Docker 명령](install.md#run-with-docker)에서 이미지로 `shrimply-project:local`을 사용하세요.
