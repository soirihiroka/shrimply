# 작동 방식

`shrimply-project-server`는 HTTP/2 기반 gRPC(프로토콜 6, 기본 포트 `27486`)를 통해 공유 Shrimply 프로젝트, 리비전 기록, 콘텐츠 주소 지정 미디어, 라이브 캡처 세션을 호스팅합니다.

- **`GET /v1`**은 로그인 전 호환성 확인을 위해 프로토콜 버전, 빌드 버전, Git 리비전 및 서버 이름을 보고합니다.
- **LAN 검색**은 `SHRIMPLY_PROJECT_SERVER_DISCOVERY=0`으로 설정하지 않는 한, 루프백이 아닌 주소에서 DNS-SD를 통해 `_shrimply._tcp.local.`을 알립니다.
- **스토리지**는 메타데이터, 리비전 및 임베디드 텍스트 파일을 단일 SQLite 데이터베이스에 보관하고, 중복 제거된 바이너리 미디어는 `<database>.blobs/<sha256>`에 보관합니다(이어 올리기가 가능한 청크 업로드, 바이트 범위 읽기, 공유 파형 피크 지원). **캐시 지우기**는 로컬에 다운로드된 미디어와 Ebi 에셋을 삭제합니다.

## 공유 프로젝트

프로젝트를 생성할 때 **위치** 아래에서 [프로젝트 서버](install.md)를 선택하거나, 런처에서 기존 공유 프로젝트를 여세요. 협업자는 각자 독립적인 재생 헤드와 선택 영역을 유지합니다. 겹치지 않는 편집 내용은 최신 리비전에 병합되며, 활성 편집을 진행하려면 서버 연결이 필요합니다.

**다른 이름으로 저장**을 사용하여 로컬 `.shrimp` 파일과 인접한 `.media` 폴더를 내보낼 수 있습니다(두 항목은 반드시 함께 이동하세요). Blender 및 Manim 소스는 공유 프로젝트로 가져오기 전에 먼저 미디어로 렌더링하세요. 또한 서버는 요청 시 연결된 호스트 간에 공유 라이브 캡처 스트림과 원격 녹화를 중계합니다.

## 버전 기록

게시된 각 편집은 하나의 리비전을 생성합니다. Shrimply와 프로젝트 서버는 함께 업그레이드하세요. CLI에서는 `SERVER_URL#PROJECT_UUID` 형식으로 공유 프로젝트를 지정합니다:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

`--dry-run`을 제거하면 복원된 리비전을 새 헤드로 게시합니다(`--expected-head`는 더 새로운 편집이 도착한 경우 복원을 거부합니다).

## 프로젝트 텍스트 파일

프로젝트는 대소문자를 구분하는 경로 아래에 스크립트와 텍스트 데이터를 임베드할 수 있습니다(최대 512개 파일, 파일당 256 KiB, 총 2 MiB). 다이제스트 검사를 통해 오래된 쓰기 작업이 동시 편집을 덮어쓰는 것을 방지합니다:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

임베디드 Ebi 스크립트는 프로젝트 파일 트리 내부의 상대 경로 임포트를 해석하며, 공유 Ebi 스크립트가 가져오는 원격 HTTP 에셋은 모든 협업자를 위해 서버에 고정됩니다.
