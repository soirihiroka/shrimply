# 에디터 개발

소스에서 Shrimply를 빌드하려면 최소 **70 GB**의 여유 디스크 공간(**200 GB 이상 권장**)이 필요합니다. 모든 Rust 명령은 루트 `Makefile`을 통해 실행됩니다.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev`는 Shrimply를 빌드 및 실행하고 `target/shrimply-dev.log`에 로그를 기록합니다.

## Nix

Nix 2.27 이상(x86_64 Linux)이 필요하며 [NixOS CUDA 바이너리 캐시](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache)를 사용합니다:

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

개발 셸을 열려면 `nix develop --accept-flake-config`를 실행하세요.

## 웹 빌드

`wasm32-unknown-unknown` 타깃, Clang, Emscripten, Bun, `uv`, 그리고 `Cargo.lock`과 일치하는 `wasm-bindgen` CLI가 필요합니다:

```console
$ make dev-nori-web
```

`make nori-web`은 `target/nori-web/site`에 정적 사이트를 빌드합니다(WebGPU와 File System Access가 활성화된 Chromium에서 HTTPS 또는 루프백으로 서빙하세요). `make nori-web-check`는 브라우저 타깃을 검사합니다.

## 도구 재정의

- **Slang**: 빌드 중에 다운로드됩니다. 로컬 사본을 사용하려면 `SLANG_LIBRARY_DIR` 및 `SLANG_INCLUDE_DIR`을 설정하세요.
- **SPIR-V 도구**: `PATH` 외부에 있는 경우 `SPIRV_OPT` 및 `SPIRV_VAL`을 설정하세요.
- **FFmpeg**: `make linux-ffmpeg`는 `external/ffmpeg`에서 고정된 FFmpeg를 빌드합니다.

## 검사 및 Docker

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check`는 macOS에서 Python 및 문서 검사를 건너뜁니다.

## 창 자동화 및 테마 재정의

`SHRIMPLY_NORI_INSPECT=1`로 디버그 빌드를 실행하고(에디터 창을 열려면 프로젝트 경로 전달), stdin으로 줄바꿈으로 구분된 JSON 요청(`wait_for`, `snapshot`, `click`, `move`, `drag`, `scroll`, `press`, `type`, `screenshot`, `close`)을 전송하세요. 응답은 `id`로 매칭되어 stdout으로 반환됩니다.

```json
{"id":0,"method":"wait_for","selector":"button.project-menu","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":4,"method":"close"}
```

선택적 환경 변수를 사용하여 실행 시 저장된 외관을 재정의할 수 있습니다:

| 변수 | 예시 | 효과 |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | 창 스타일을 재정의합니다(macOS에서는 `liquid-glass`, Android에서는 `material-expressive`, 그 외에는 `adwaita`). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | 테마 강조 색상(및 Material Expressive 시드)을 재정의합니다. |

## 라이선스

Shrimply는 GNU General Public License 버전 3 이상에 따라 라이선스가 부여됩니다. 비자유 GPU SDK, 카메라 RAW 및 FDK AAC 약관은 [라이선스](../licenses.md#nonfree-sdk-and-codec-terms)를 참조하고, 카메라 RAW 워커 설정은 [비자유 코덱](integrations/nonfree-codecs.md)을 참조하세요.
