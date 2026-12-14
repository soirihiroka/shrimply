# 기여하기

변경 사항을 제출하기 전에 [기여 약관](https://github.com/soirihiroka/shrimply/blob/main/CONTRIBUTING.md)을 읽어보세요.

## 문서

문서는 `docs/package.json`에 고정된 Bun 버전을 사용합니다. rustup을 통해 Rust를 설치하고 Ebi 플레이그라운드를 위해 Clang을 설치하세요. 빌드 시 Linux 및 macOS에서 필요에 따라 Rust WebAssembly 타깃을 설치하고 고정된 wasm-bindgen CLI를 다운로드합니다.

저장소 루트에서 문서에 사용되는 아이콘을 체크아웃하세요.

```console
$ git submodule update --init external/adwaita-icon-theme external/icon-development-kit
```

실시간 미리보기를 위해 `docs/`에서 `bun install --frozen-lockfile` 및 `bun run dev`를 실행하세요. 저장소 루트에서 `make docs-check`를 실행하면 링크와 앵커를 검증하고 `docs/build/`를 빌드합니다.

Cloudflare Pages의 경우 저장소 루트를 기준으로 빌드 명령어에는 `make docs`를, 출력 디렉터리에는 `docs/build`를 사용하세요.
