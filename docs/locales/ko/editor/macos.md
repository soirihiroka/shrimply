# macOS

## 요구 사항

- **OS:** macOS 15 이상.
- **하드웨어:** Apple Silicon 또는 Intel Mac.

## Intel Mac에 설치

[릴리스](https://github.com/soirihiroka/shrimply/releases)에서 `macos-x86_64.zip` 파일을 다운로드하고 압축을 푼 뒤 앱을 응용 프로그램 폴더로 옮기세요.

## Homebrew로 설치 (Apple Silicon)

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
