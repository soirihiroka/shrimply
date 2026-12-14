# 프로젝트 서버 설치

## Docker로 실행

자격 증명을 포함한 `project-server.env` 파일을 생성하세요(이 계정은 서버의 모든 프로젝트에 접근합니다):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

`project-server.env` 옆에 `compose.yaml`을 저장하고 `docker compose up -d`로 시작하세요:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:dev
    restart: unless-stopped
    env_file:
      - project-server.env
    ports:
      - "127.0.0.1:27486:27486"
    volumes:
      - shrimply-projects:/data

volumes:
  shrimply-projects:
```

이렇게 하면 로컬 사용이나 리버스 프록시를 위해 `127.0.0.1:27486`에 바인딩됩니다. DNS-SD 검색을 통한 직접 LAN 접근이 필요한 경우 `ports`를 `network_mode: host`로 바꾸고, Docker가 컨테이너 ID를 보고하지 않도록 `SHRIMPLY_PROJECT_SERVER_NAME`을 설정하세요.

## 스토리지

서버는 `/data/projects.sqlite`(메타데이터 및 임베디드 텍스트)와 함께 `/data/projects.sqlite.blobs/`(데이터베이스 경로에 `.blobs`를 추가해 파생된 콘텐츠 주소 지정 미디어)를 저장합니다.

명명된 볼륨 대신 호스트 디렉터리를 바인드 마운트하려면 컨테이너 UID/GID `10001`이 쓸 수 있도록 권한을 설정한 뒤(예: `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) `/data`에 마운트하세요(선택적으로 두 번째 디스크를 `/data/projects.sqlite.blobs`에 마운트할 수도 있습니다). 두 경로를 함께 백업하거나 이동하기 전에는 먼저 서버를 중지하세요.

## 구성

### 환경 변수

| 변수 | 필수 | 기본값 | 설명 |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | 예 | — | 로그인 사용자 이름(비어 있지 않아야 하며 `:`를 포함할 수 없음). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | 예 | — | 로그인 비밀번호(비어 있지 않아야 함). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | 아니요 | 호스트 이름 | `GET /v1`, 카탈로그 및 LAN 검색에 표시되는 이름(최대 80자). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | 아니요 | 켜짐(비루프백) | LAN DNS-SD(`_shrimply._tcp.local.`)를 비활성화하려면 `0`으로 설정하세요. |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | 아니요 | 꺼짐 | 원격 재시작/업그레이드를 위한 `packaging/project-server-maintenance.py`의 Unix 소켓 경로. |
| `SHRIMPLY_BUILD_GIT_HASH` | 아니요 | — | `GET /v1` 및 `--build-info`에서 보고하는 40자 커밋 SHA(원격 유지보수에 필수). |

### CLI 인수

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

- `LISTEN_ADDRESS`의 기본값은 `0.0.0.0:27486`입니다.
- Docker에서 `DATABASE_PATH`의 기본값은 `/data/projects.sqlite`입니다.
- `--version` 및 `--build-info`는 버전/프로토콜 메타데이터를 출력하고 종료합니다.

## Shrimply에서 연결

1. **설정 → 서버 → 프로젝트 서버**에서 서버 URL(예: `http://127.0.0.1:27486`)을 추가하고 로그인하세요(또는 `shrimply project login`을 사용하세요). 포트 없이 호스트 이름만 입력하면 먼저 HTTPS를 시도하고, 그다음 `27486` 포트로 HTTP를 시도합니다.
2. 런처에서 [공유 프로젝트를 생성하거나 엽니다](index.md#shared-projects).

리버스 프록시 뒤에서 운영하는 경우 HTTPS를 종료하고 `GET /v1`, `/shrimply.project.v4.ProjectSignIn/*`, `/shrimply.project.v4.ProjectService/*`를 평문 HTTP/2로 전달하세요(URL 경로 접두사는 제거하세요).

## 원격 재시작 및 업그레이드

Linux Docker Compose 호스트에서 유지보수 관리자를 실행하세요:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

소켓 파일 자체가 아니라 `./project-server-maintenance:/maintenance`를 컨테이너에 바인드 마운트하고, `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock`을 설정하며, 리버스 프록시를 사용하는 경우 `/shrimply.project.maintenance.v1.ProjectMaintenance/*`를 전달하세요.

| 옵션 | 기본값 | 설명 |
| --- | --- | --- |
| `--compose-file` | 필수 | `compose.yaml` 경로. |
| `--socket` | 필수 | Unix 소켓의 호스트 경로. |
| `--service` | `shrimply-project-server` | Compose 서비스 이름. |
| `--server-uid` | `10001` | 소켓에 연결할 수 있는 호스트 UID. |
| `--pull` | 꺼짐 | 5분마다 레지스트리에서 업그레이드를 폴링합니다(설정하지 않으면 15초마다 로컬 이미지를 확인해 재시작합니다). |
