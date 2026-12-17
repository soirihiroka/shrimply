# macOS

## 요구 사항

- **OS:** macOS 15 이상.
- **하드웨어:** Apple Silicon Mac.
- **패키지 관리자:** [Homebrew](https://brew.sh).

## Homebrew로 설치

Shrimply cask를 설치합니다:

```console
$ brew install --cask soirihiroka/tap/shrimply
```

최신 빌드로 업데이트하려면:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
```

## 플랫폼 참고 사항

- Cask는 설치 및 업그레이드 시 macOS 격리(quarantine) 속성을 자동으로
  제거합니다(Shrimply는 애드혹 서명되어 있습니다).
- Shrimply는 macOS에서 기본적으로 Liquid Glass 창 스타일을 사용합니다. 스타일은
  **설정 → 외관**에서 변경할 수 있습니다.
