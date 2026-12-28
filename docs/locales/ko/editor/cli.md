# CLI

데스크톱에서는 **설정 → 통합 → 명령줄**에서 **설치**를 선택하여 `shrimply`와 `ebi`를 `PATH`에 추가할 수 있습니다(이후 터미널을 다시 여세요). `ebi` 링크는 동일한 실행 파일을 통해 [Ebi CLI](../ebi/cli.md)를 실행합니다.

## 명령 찾기

```console
$ shrimply --help
$ shrimply cli search "trim a clip"
$ shrimply clips trim --help
$ shrimply schema clips trim
```

`--project PATH`를 사용하여 프로젝트를 선택하고 `--dry-run`을 사용하여 지원되는 편집 작업을 미리 볼 수 있습니다.

## 프로젝트 및 활성 세션

```console
$ shrimply project list --server http://localhost:27486 --query "Demo"
$ shrimply project sessions list
```

두 명령 모두 `--project`에 전달하거나 `SHRIMPLY_PROJECT`(로컬 `.shrimplydb` 경로 또는 `SERVER_URL#PROJECT_UUID`)로 설정할 수 있는 `target`을 반환합니다. 클립 대상을 반복 지정하지 않으려면 `SHRIMPLY_CLIP`을 `clips list`에서 얻은 클립 UUID로 설정하세요. 명시적 플래그가 환경 변수 기본값보다 우선합니다.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

새 데스크톱 프로젝트의 경우 사용하지 않는 데이터베이스 경로를 선택합니다. 기존 `.shrimp` 스냅샷을 열어 새 복사본으로 가져옵니다. `--destination`을 생략하면 스냅샷 옆에 사용하지 않는 파일 이름을 자동으로 사용합니다.

```console
$ shrimply --project demo.shrimplydb project create --name Demo
$ shrimply --project demo.shrimplydb project export --destination demo.shrimp
$ shrimply --project demo.shrimp project open --destination review.shrimplydb
$ shrimply --project review.shrimplydb project history list --grouped
$ shrimply --project review.shrimplydb project history checkout --revision 0
```

반환된 `target`을 다음 `--project` 인수로 사용하여 해당 체크아웃을 편집합니다. 데이터베이스 경로만 지정하면 기본 브랜치를 따릅니다. 로컬 프로젝트와 공유 프로젝트는 동일한 [기록 명령](../servers/project-server.md#cli-version-history)을 사용합니다.

## 프로젝트 렌더링

편집기를 열지 않고 `.shrimplydb` 프로젝트를 렌더링합니다(활성 세션이 있으면 해당 세션의 현재 스냅샷을 사용하여 렌더링합니다):

```console
$ shrimply render --project project.shrimplydb -o video.mp4
$ shrimply render --help
```

[외부 타임라인](interchange.md)을 가져온 다음 먼저 편집기에서 `.shrimplydb`로 저장하세요. Blender 및 Manim 소스는 미리 **설정 → 신뢰할 수 있는 소스**에서 승인되어 있어야 합니다.

## 재생 벤치마크

- `shrimply player performance --project project.shrimplydb`는 열려 있는 편집기 세션에서 롤링 평균/P95/P99 타이밍(나노초 단위)을 읽어옵니다.
- `shrimply player benchmark --project project.shrimplydb --frames 120`은 미리보기 워커만 단독으로 측정하여 처리량, 지연 시간 및 단계별 프로파일링을 보고합니다. 처리량 패스 전에 프로젝트 프레임 속도로 최초 재생 1회와 반복 재생 1회를 추가하려면 `--replays 1`을 지정하세요. 워커의 미리보기 범위를 설정하려면 `--preview-extent '[1280,720]'`을 사용합니다.
- `shrimply player benchmark --project project.shrimplydb --editor --frames 120 --replays 1`은 별도의 편집기 창을 열어 처음 120프레임을 두 번 재생한 뒤 창을 닫고 결과를 보고합니다. 편집기는 실제 미리보기 크기를 사용합니다.

두 벤치마크 모드 모두 저장된 프로젝트를 읽습니다. 재생을 시작하지 않고 요청만 검증하려면 `--dry-run`을, 특정 콘텐츠 리비전을 요구하려면 `--if-revision REVISION`을 사용하세요.

벤치마크 창이 화면에 보이도록 유지하고 트랜스포트 및 창 크기를 변경하지 마세요. 편집기 모드에는 로컬 데이터베이스 또는 공유 프로젝트가 필요합니다. 편집기는 평소의 오디오, 타임라인 및 미리보기 설정으로 재생합니다. 실행 결과에는 요청된 미리보기 범위(픽셀 단위)와 표시된 각 화면의 텍스처 크기가 보고됩니다. 제한 없는 미리보기 렌더링은 null 범위로 표시됩니다.

`presentations`의 각 항목은 예약된 프로젝트 프레임 하나에 해당하며, 재생 시작 시점을 기준으로 요청 시간, 워커 완료 시간 및 창 표시 시간을 기록합니다. 표시(presentation)는 편집기가 창 버퍼를 컴포지터에 제출한 시점을 의미하며, 물리적 디스플레이 스캔아웃을 측정하지는 않습니다.

- `latency_ns`는 재생 클럭의 예약된 프레임 경계부터 표시까지의 시간을 측정하며, 실제 요청 소요 시간을 하한선으로 삼습니다.
- `missed_frames`에는 지연, 건너뜀 및 미표시 프레임이 포함됩니다. `max_consecutive_misses`는 가장 긴 연속 누락 구간을 나타냅니다.
- `p95_ns`는 전체 패스를 기준으로 순위를 매깁니다. 표시되지 않은 프레임은 측정된 모든 지연 시간보다 뒤 순위로 배치됩니다. 이로 인해 95번째 백분위수가 누락된 프레임에 해당하면 결과는 null이 됩니다.
- `p95_delivery_interval_ns`는 연속으로 표시된 화면 사이의 간격을 측정합니다. `profile`의 타이밍 행은 가장 최근 샘플만 포함합니다.
