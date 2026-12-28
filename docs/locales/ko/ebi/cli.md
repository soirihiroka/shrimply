# CLI

[데스크톱 CLI 설치 프로그램](../editor/cli.md)은 `ebi`와 `shrimply`를 모두 추가합니다.
Ebi 도구는 `ebi`로 직접 실행하거나 `shrimply ebi`를 통해 실행할 수 있습니다.
독립 실행형 `ebi` 바이너리도 이러한 도구를 지원합니다.

```console
$ shrimply ebi check scene.ebi
$ shrimply ebi watch scene.ebi --output preview.png
$ shrimply ebi render scene.ebi --time 500ms --output frame.png
$ shrimply ebi render deck.ebi --page 2 --output slide-02.png
$ shrimply ebi pages deck.ebi --output slides/
$ shrimply ebi video scene.ebi --output animation.mp4
```

## 스크립트 및 대화형 세션

`ebi run FILE`는 마지막 표현식 또는 명시적인 `return`의 값을 출력합니다.
결과가 없는 진입점은 `()`를 출력합니다. 표준 입력을 사용하려면 `ebi run -`를,
구조화된 결과를 얻으려면 `--json`을 사용하세요.

```console
$ printf 'let price = 12\nprice * 3\n' | ebi run -
36
$ ebi repl
```

Ebi 프롬프트에서 표현식을 입력하거나 함수를 정의하세요.

```ebi-repl
> let price = 12
> fn triple(value: Number): Number {
...     return value * 3
... }
> triple(price)
36
```

REPL에서 Tab 키를 누르면 Ebi 이름, 멤버 및 이름 지정 인수를 자동 완성할 수 있습니다.
화살표 키를 사용해 줄을 편집하거나 세션 기록을 불러올 수 있습니다. 닫히지 않은 블록과
호출은 `...` 프롬프트에서 이어집니다. Ctrl-C는 현재 입력을 지우고, `.reset`은
세션의 정의를 초기화하며, Ctrl-D 또는 `.exit`는 세션을 종료합니다.
가져오기와 에셋은 stdin 및 REPL의 경우 현재 디렉터리에서, `ebi run FILE`의 경우
스크립트 디렉터리에서 확인됩니다. 두 하위 명령 모두 `shrimply ebi`에서도 작동합니다.

## 하위 명령

* `lint`: 데이터 에셋을 로드하거나 프레임을 빌드하지 않고 진입 파일과 가져온 파일을 파싱 및 타입 검사하여 정적 성능 경고를 보고합니다.
* `check`: 값을 완전히 평가하고 시각적 계약을 검증하며 네이티브 지오메트리 검사를 강제 수행합니다.
* `fmt FILE`: 소스를 평가하지 않고 표준 서식이 적용된 소스를 출력합니다. 변경이 필요한 경우 종료 코드 1로 종료하려면 `--check`를, 원자적으로 제자리에서 업데이트하려면 `--write`를, stdin의 경우 `-`를 사용하세요. 레이아웃 플래그: `--indent-width 2`, `--line-width 80`, `--tabs`. `lint`/`check --check-format`을 `--deny-warnings`와 함께 사용하면 서식을 강제할 수 있습니다(코드 `F101`).
* `duration`: 렌더링 없이 정확한 타임라인 지속 시간을 계산합니다. 명시적인 무기한 애니메이션의 경우 유한한 앞부분과 함께 `forever`를 보고합니다.
* `inspect`: 소스 종속성, 리플렉트된 입력, 확인된 타입 및 심볼, 시간 레이아웃, 검증 근거 및 진단을 JSON으로 내보냅니다.
* `render` / `pages` / `video` / `watch`: 단일 프레임 렌더링(`--time`, `--frame` 또는 1부터 시작하는 `--page`), 모든 프레젠테이션 페이지를 출력 디렉터리로 렌더링(`pages --output DIR`), H.264 MP4 비디오 내보내기, 또는 파일 시스템 변경 사항을 감시하여 자동으로 다시 렌더링합니다. 무기한 씬의 비디오 내보내기에는 유한한 `--duration`이 필요합니다.
* `profile`: PNG 래스터화나 인코딩 없이 준비 단계 및 콜드/웜 프레임 패스를 측정합니다.

데스크톱 설치 버전에서는 `ebi video` 또는 `shrimply ebi video`를 통해
GPU 프레임을 플랫폼의 H.264 인코더로 전송합니다. 별도로 빌드된 독립 실행형
실행 파일은 `--ffmpeg PATH`를 받아 선택한 FFmpeg 실행 파일로 RGBA를 스트리밍합니다.

## 리플렉트된 입력 재정의

`--set`을 사용하여 `reflect(...)` 입력에 타입이 지정된 JSON 값을 전달합니다. 이 예제를 `scene.ebi`로 저장하세요.

```ebi
let seconds = reflect(2)
wait(seconds * 1s)
```

```console
$ shrimply ebi check scene.ebi --set scene.ebi::seconds=4
```

## 기본값, 플래그 및 종료 코드

* 기본값: `1920×1080`, `30` FPS, `96` DPI(`--width`, `--height`, `--fps`, `--dpi`로 재정의 가능).
* `--progress`는 stdout을 변경하지 않고 stderr에 단계별 로컬 JSON 진행 상황을 출력합니다.
* `--warn-operations N` 및 `--warn-prepare-ms N`은 실행 제한이 아닌 경고 임계값을 조정합니다.
* 종료 상태: 성공 시 `0`, 유효성 검사/평가 오류 또는 `--deny-warnings`에 의해 거부된 경고 발생 시 `1`, 잘못된 인수인 경우 `2`.
