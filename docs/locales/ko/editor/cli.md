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

두 명령 모두 `--project`에 전달하거나 `SHRIMPLY_PROJECT`(로컬 `.shrimp` 경로 또는 `SERVER_URL#PROJECT_UUID`)로 설정할 수 있는 `target`을 반환합니다. 클립 대상을 반복해서 입력하지 않으려면 `SHRIMPLY_CLIP`을 `clips list`에서 얻은 클립 UUID로 설정하세요. 명시적 플래그는 환경 변수 기본값을 재정의합니다.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

## 프로젝트 렌더링

에디터를 열지 않고 `.shrimp` 프로젝트를 렌더링합니다(활성 세션이 있는 경우 렌더링에 현재 스냅샷이 사용됩니다):

```console
$ shrimply render --project project.shrimp -o video.mp4
$ shrimply render --help
```

먼저 에디터에서 [외부 타임라인](interchange.md)을 가져와 `.shrimp`로 저장하세요. Blender 및 Manim 소스는 이미 **설정 → 신뢰할 수 있는 소스**에서 승인되어 있어야 합니다.

## 재생 벤치마크

- `shrimply player performance --project project.shrimp`는 열려 있는 에디터 세션에서 롤링 평균/P95/P99 타이밍(나노초 단위)을 읽습니다.
- `shrimply player benchmark --project project.shrimp --frames 120`은 네이티브 미리보기 워커에서 헤드리스 콜드 및 웜 패스를 실행하고 처리량, 지연 시간 및 단계별 프로파일링을 보고합니다.
