# Ebi 개발

저장소 루트에서 아이콘 서브모듈을 초기화하고 Ebi 워크스페이스를 빌드하거나 검사하세요:

```console
$ git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
$ make -C editor/crates/ebi build
$ make ebi-check
```

`editor/crates/ebi/target/web`에 WebAssembly 브라우저 플레이어를 빌드하려면 `wasm32-unknown-unknown` 타깃, Clang, Bun, 그리고 `Cargo.lock`에 고정된 버전의 `wasm-bindgen`을 설치한 다음 `make -C editor/crates/ebi web`을 실행하세요.

## 번들 아트워크 및 글꼴

Ebi는 각 오픈 소스 라이선스에 따라 서드파티 아이콘 카탈로그와 수식 글꼴을 번들로 제공합니다:

- **Microsoft Fluent UI System Icons** (MIT) — [Fluent UI System Icons 라이선스](../_ebi/Fluent-LICENSE)
- **Google Material Symbols** (Apache 2.0) — [Material Symbols 라이선스](../_ebi/Material-LICENSE)
- **RaTeX** (MIT) 및 **KaTeX 수식 글꼴** (SIL Open Font License 1.1) — [THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)를 참고하세요
