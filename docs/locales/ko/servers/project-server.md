# 프로젝트 서버

로컬 또는 원격 머신에서 공유 Shrimply 프로젝트, 리비전 기록, 동기화 미디어,
실시간 캡처 세션을 호스팅합니다(기본 포트 `27486`).

## Docker Compose로 실행

자격 증명을 담은 `project-server.env` 파일을 만듭니다(이 계정은 서버의 모든
프로젝트에 접근합니다).

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

`project-server.env` 옆에 `compose.yaml`을 저장하고 `docker compose up -d`로
컨테이너를 시작합니다.

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:tumbleweed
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

이 설정은 로컬 접근이나 리버스 프록시를 위해 `127.0.0.1:27486`에 바인딩됩니다.
자동 DNS-SD 검색을 포함한 직접 LAN 접근을 사용하려면 `ports`를
`network_mode: host`로 바꾸고 Docker가 컨테이너 ID를 알리지 않도록
`SHRIMPLY_PROJECT_SERVER_NAME`을 설정하세요.

## Shrimply 연결

1. **설정 → 서버 → 프로젝트 서버**를 열고 서버 URL(예: `http://127.0.0.1:27486`)을
   추가한 뒤 로그인하거나, [CLI](../editor/cli.md)에서 `shrimply project login`을
   실행하세요. 스킴이 없는 호스트 이름은 먼저 HTTPS를 시도한 다음 `27486` 포트로
   HTTP를 시도합니다.
2. 새 프로젝트를 만들 때 **위치**에서 서버를 선택하거나, 런처에서 기존 공유
   프로젝트를 여세요.

리버스 프록시 뒤에서는 HTTPS를 종단하고 URL 경로 접두사를 제거한 뒤
`GET /v1`, `/shrimply.project.v4.ProjectSignIn/*`,
`/shrimply.project.v4.ProjectService/*`를 평문 HTTP/2로 전달하세요.

## 공유 프로젝트 및 버전 기록

데스크톱 데이터베이스와 공유 프로젝트는 동일한 기록 그래프를 사용합니다. 편집기에서 **프로젝트 설정 → 기록**을 열거나 런처에서 **속성 → 기록**을 여세요. 그래프에는 모든 브랜치가 최신 리비전 순으로 표시됩니다. 각 점은 하나의 리비전입니다. 색상이 있는 선을 아래로 따라가면 브랜치가 시작된 지점을 확인할 수 있습니다. **HEAD**는 현재 열려 있는 브랜치를, 별표는 기본 브랜치를 나타냅니다.

리비전을 선택하면 그래프 아래에 설명과 부모 리비전 이후의 변경 사항이 표시됩니다. 편집된 각 속성에는 이전 값과 새 값이 함께 표시됩니다(예: **캔버스 너비** 1920 → 1080). 사이드바에서 브랜치나 체크포인트를 선택하면 해당 위치로 이동합니다. 행을 마우스 오른쪽 버튼으로 클릭하거나 **⋮** 메뉴를 열어 해당 리비전에 대한 작업을 수행합니다. **여기서부터 비교**는 비교를 중지할 때까지 선택한 리비전을 시작점으로 사용합니다.

화살표를 사용하여 편집 내역을 펼치거나 접습니다. 분기점(fork point)은 그룹이 접혀 있어도 계속 표시됩니다. 그래프는 상속된 편집 내역을 해당 편집이 이루어진 브랜치에 한 번만 표시합니다.

- **미리보기**는 별도의 데스크톱 창에서 읽기 전용 복사본을 엽니다.
- **이 버전으로 전환**은 원하는 리비전의 편집 가능한 복사본을 엽니다. 첫 번째 변경 사항을 저장하면 해당 리비전에서 새 브랜치가 생성됩니다. 편집하지 않고 닫으면 새 브랜치가 만들어지지 않습니다.
- 리비전을 선택하여 해당 브랜치를 열거나 이름을 변경하거나 **기본값으로 설정**할 수 있습니다. 기본값 변경은 이후에 프로젝트를 열 때부터 적용됩니다. 이미 다른 브랜치에서 작업 중인 편집자는 현재 브랜치에 그대로 유지됩니다.
- **체크포인트 만들기…**은 리비전에 제목과 선택적 설명을 지정합니다. 체크포인트는 공동 작업자의 작업을 포함하여 이전 체크포인트 이후의 모든 편집 내역을 하나로 묶습니다. 이후의 편집 내역은 브랜치 끝부분에 새 그룹을 형성합니다. 그룹을 펼치면 개별 편집 내역을 비교, 체크아웃하거나 체크포인트를 생성할 수 있습니다. 펼침 상태는 사용자 화면에만 로컬로 적용됩니다.
- 체크포인트는 해당 리비전을 포함하는 모든 브랜치에 표시됩니다. 예를 들어 선형 기록에서 리비전 10과 30의 체크포인트 사이에 있는 리비전 20에 체크포인트를 추가하면 그룹이 11–20과 21–30으로 분할됩니다. 체크포인트를 제거하면 그룹이 다시 합쳐집니다. 모든 리비전은 그대로 유지됩니다.

같은 브랜치의 공동 작업자는 각자 독립적인 재생 헤드와 선택 영역을 유지합니다. Shrimply는 호환되는 편집 내용을 최신 리비전에 자동으로 적용합니다. 동시 편집이 충돌하면 **새 브랜치로 저장**을 통해 내 초안을 별도 브랜치에 보존하고 열 수 있습니다. **브랜치 다시 불러오기**는 내 초안을 공유 버전으로 바꾸기 전에 확인을 요청합니다. 실시간 편집에는 서버 연결이 필요합니다. 각 리비전은 최대 하나의 부모만 가집니다. 브랜치 간 병합은 지원되지 않습니다.

- **다른 이름으로 저장…**은 현재 공유 리비전을 새 로컬 `.shrimplydb` 프로젝트나 `.shrimp` 스냅샷으로 저장합니다. 서버 기록은 서버에 그대로 남습니다. 저장된 파일과 함께 인접한 `.media` 폴더를 유지하세요.
- [Blender](../editor/integrations/blender.md) 및 [Manim](../editor/integrations/manim.md) 씬은 로컬 데스크톱 프로젝트에서만 지원됩니다. 외부 로컬 도구를 실행하고 서버에 번들되지 않은 로컬 임포트나 외부 에셋에 의존하기 때문입니다. 공유 프로젝트에 추가하기 전에 미디어 파일로 렌더링하세요.
- **설정 → 캐시 → 지우기**는 서버 저장소에 영향을 주지 않고 로컬에 다운로드된 미디어와 고정된 원격 Ebi 에셋을 제거합니다.

### CLI 버전 기록

Shrimply와 프로젝트 서버는 함께 업그레이드하세요. CLI에서 공유 프로젝트의 현재 기본 브랜치를 따르려면 `SERVER_URL#PROJECT_UUID`로 지정합니다.

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history branches
shrimply --project "$shared_project" project history list --grouped
shrimply --project "$shared_project" project history checkout --revision 8
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history checkpoint --revision 12 --name 'Review cut' --description 'Trimmed the opening scene'
shrimply --project "$shared_project" --dry-run project history remove-checkpoint --revision 12
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

해당 브랜치에 계속 머물려면 `checkout` 또는 `branches`에서 반환된 `target`을 다음 `--project` 인수로 사용하세요. 체크아웃할 때마다 새 target이 생성됩니다. 계속 편집하려면 동일한 target을 재사용하세요. `branches`에서 얻은 브랜치 ID를 사용하여 `project history rename-branch --branch UUID --name NAME` 및 `project history make-default --branch UUID`를 실행할 수 있습니다. 모든 편집 내역을 나열하려면 `--grouped`를 생략하세요.

`restore`에서 `--dry-run`을 생략하면 복원된 리비전이 새 HEAD로 게시됩니다(`--expected-head`는 그사이에 새 편집이 반영된 경우 작업을 중단합니다).

### 임베디드 프로젝트 텍스트 파일

프로젝트는 대소문자를 구분하는 경로 아래에 스크립트와 텍스트 데이터를 임베드할 수
있습니다.

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

임베디드 Ebi 스크립트는 프로젝트 파일 트리 내에서 상대 경로 가져오기를 해석하며,
공유 Ebi 스크립트가 가져오는 원격 HTTP 에셋은 모든 협업자를 위해 서버에 고정됩니다.

## 스토리지, 구성 및 업그레이드

컨테이너는 `/data/projects.sqlite`와 함께 `/data/projects.sqlite.blobs/`를 저장합니다. 명명된 볼륨 대신 호스트 디렉터리를 바인드 마운트하려면 UID/GID `10001`이 쓸 수 있도록 권한을 설정하고(예: `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) `/data`에 마운트하세요. 두 경로를 함께 백업하거나 이동하기 전에 서버를 중지하세요.

프로젝트 프로토콜 7을 위해 편집기와 서버를 함께 업그레이드하세요. 첫 실행 전에 두 경로를 모두 백업하세요. 업그레이드 시 기존 리비전은 **Main**에 배치되고 ID는 유지되며 기존 버전 이름은 체크포인트로 변환됩니다. 롤백하려면 업그레이드 전 데이터베이스와 blob을 함께 복원하세요.

### 환경 변수 및 CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

`LISTEN_ADDRESS`의 기본값은 `0.0.0.0:27486`이며, Docker에서 `DATABASE_PATH`의
기본값은 `/data/projects.sqlite`입니다(`--version`과 `--build-info`는 버전
메타데이터를 출력하고 종료합니다).

| 변수 | 필수 | 기본값 | 설명 |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | 예 | 없음 | 로그인 사용자 이름(비어 있을 수 없음, `:` 불가). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | 예 | 없음 | 로그인 비밀번호(비어 있을 수 없음). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | 아니요 | 호스트 이름 | 카탈로그 및 LAN 검색용 표시 이름(최대 80자). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | 아니요 | 켜짐(비루프백) | `0`으로 설정하면 LAN DNS-SD(`_shrimply._tcp.local.`)를 비활성화합니다. |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | 아니요 | 꺼짐 | 원격 재시작/업그레이드를 위한 `packaging/project-server-maintenance.py`의 Unix 소켓 경로. |
| `SHRIMPLY_BUILD_GIT_HASH` | 아니요 | 없음 | 원격 유지 관리 검증에 필요한 40자 커밋 SHA. |

### 원격 재시작 및 업그레이드

Linux Docker Compose 호스트에서 Compose와 함께 유지 관리 매니저를 실행합니다.

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

컨테이너에 `./project-server-maintenance:/maintenance`를 바인드 마운트하고
(소켓 파일 자체가 아니라 디렉터리를 마운트),
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock`을
설정하세요. 리버스 프록시를 사용한다면
`/shrimply.project.maintenance.v1.ProjectMaintenance/*`도 전달하세요.

| 옵션 | 기본값 | 설명 |
| --- | --- | --- |
| `--compose-file` | 필수 | `compose.yaml` 경로. |
| `--socket` | 필수 | Unix 소켓의 호스트 경로. |
| `--service` | `shrimply-project-server` | Compose 서비스 이름. |
| `--server-uid` | `10001` | 소켓 연결이 허용된 호스트 UID. |
| `--pull` | 꺼짐 | 업그레이드를 위해 5분마다 레지스트리를 폴링(그렇지 않으면 재시작을 위해 15초마다 로컬 이미지 확인). |
