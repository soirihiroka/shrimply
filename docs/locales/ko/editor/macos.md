# macOS

## 요구 사항

- **OS:** macOS 15 이상.
- **하드웨어:** Metal 및 VideoToolbox를 지원하는 Apple Silicon 또는 Intel Mac.

## Intel Mac에 설치

[Releases](https://github.com/soirihiroka/shrimply/releases)에서 해당 채널의 `macos-x86_64.zip` 아카이브를 다운로드해 압축을 풀고 앱을 응용 프로그램(Applications) 폴더로 옮깁니다. 이 빌드들은 애드혹(ad-hoc) 서명을 사용합니다. 선택 사항인 RED 및 Blackmagic RAW 다운로드는 macOS의 Apple Silicon에서만 지원됩니다.

## Homebrew로 설치 (Apple Silicon)

Shrimply Tumbleweed(`main`의 롤링 빌드)를 설치합니다:

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Tumbleweed와 함께 Shrimply Dev(`dev`의 활성 개발 빌드)를 `Shrimply Dev.app`으로 설치하려면:

```console
$ brew install --cask soirihiroka/tap/shrimply-dev
```

최신 빌드로 업데이트하려면:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
$ brew upgrade --cask soirihiroka/tap/shrimply-dev
```

## 플랫폼 참고 사항

- 두 cask 모두 설치 및 업그레이드 시 macOS 격리(quarantine) 속성을 자동으로 제거합니다(Shrimply는 애드혹 서명됨).
- Shrimply는 macOS에서 기본적으로 Liquid Glass 창 스타일을 사용합니다. 스타일은 **설정 → 외관**에서 변경할 수 있습니다.
