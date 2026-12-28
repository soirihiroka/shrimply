# 에디터 개발

Shrimply를 소스에서 빌드하려면 최소 **70 GB**의 여유 디스크 공간(**200 GB 이상 권장**)이 필요합니다. 모든 Rust 빌드 및 검사 작업은 루트 `Makefile`을 통해 실행하세요.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev`는 Shrimply를 빌드하고 실행하며, `target/shrimply-dev.log`에 로그를 기록합니다.

## Nix

x86-64 Linux의 Nix 2.27 이상이 필요하며 [NixOS CUDA 바이너리 캐시](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache)를 사용합니다.

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

대화형 개발 셸을 열려면 `nix develop --accept-flake-config`를 실행하세요.

## 웹 빌드

`wasm32-unknown-unknown` 타깃, Clang, Emscripten, Bun, `uv`, 그리고 `Cargo.lock`에 고정된 버전의 `wasm-bindgen` CLI가 필요합니다.

```console
$ git submodule update --init --recursive
$ make dev-nori-web
```

`make nori-web`은 정적 사이트를 `target/nori-web/site`에 빌드하며(HTTPS 또는 `localhost`로 제공, 브라우저 저장소 및 사용법은 [웹](web.md) 참고), `make nori-web-check`는 브라우저 타깃을 검사합니다.

## 도구 재정의, 검사 및 Docker

- **Slang:** 빌드 중 자동으로 다운로드됩니다. 로컬 설치본을 사용하려면 `SLANG_LIBRARY_DIR`과 `SLANG_INCLUDE_DIR`을 설정하세요.
- **SPIR-V 도구:** `PATH` 외부에 있는 경우 `SPIRV_OPT`와 `SPIRV_VAL`을 설정하세요.
- **FFmpeg:** `make linux-ffmpeg`는 `external/ffmpeg` 아래의 고정 체크아웃을 빌드합니다.

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

macOS에서는 `make check`가 Python 및 문서 검사를 건너뜁니다.

## 창 자동화 및 테마 재정의

`SHRIMPLY_NORI_INSPECT=1`로 디버그 빌드를 실행하고(에디터 창을 열려면 프로젝트 경로 전달), stdin으로 줄 바꿈 구분 JSON 명령(`wait_for`, `snapshot`, `click`, `move`, `drag`, `scroll`, `press`, `type`, `screenshot`, `close`)을 전송하세요. 응답은 `id`로 매칭되어 stdout으로 반환됩니다.

```json
{"id":0,"method":"wait_for","selector":"preview","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":3,"method":"screenshot","crop":"preview","path":"/tmp/nori-preview.png"}
{"id":4,"method":"screenshot","crop":[16,48,280,120],"path":"/tmp/nori-detail.png"}
{"id":5,"method":"click","target":"button.project-menu"}
{"id":6,"method":"close"}
```

편집기가 준비되어야 하는 명령을 실행하기 전에 `wait_for` 응답을 기다리세요. 전체 프레임을 캡처하려면 `crop`을 생략합니다. 일부만 캡처하려면 `snapshot`의 노드 ID(예: `preview`, `inspector`, `timeline`) 또는 논리적 창 좌표의 `[x, y, width, height]` 범위를 사용하세요. Ika는 겹치는 UI를 포함하여 합성된 픽셀을 캡처합니다. Nori는 창 인셋과 디스플레이 배율을 고려하여 정수 픽셀로 바깥쪽 반올림하고 프레임에 맞춰 자릅니다. 응답에는 물리적 픽셀 `origin`, `width`, `height`가 포함됩니다. 비어 있거나 화면 밖으로 완전히 벗어난 자르기 영역은 파일을 쓰지 않고 오류를 반환합니다.

| 환경 변수 | 예시 | 효과 |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | 창 스타일을 재정의합니다(macOS에서는 `liquid-glass`, Android에서는 `material-expressive`, 그 외에는 `adwaita`). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | 테마 강조 색상(및 Material Expressive 시드)을 재정의합니다. |

## 라이선스

Shrimply는 GNU General Public License 버전 3 이상으로 라이선스가 부여됩니다. 비자유 GPU SDK, 카메라 RAW, FDK AAC 및 모델 가중치 약관은 [라이선스](../licenses.md)를 참고하세요.
