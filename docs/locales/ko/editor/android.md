# Android

## 요구 사항

- **OS:** Android 13 이상.
- **하드웨어:** Vulkan 1.1 및 Android Vulkan 하드웨어 기능 레벨 1을 지원하는 64비트 ARM(`arm64-v8a`) 기기.
- **패키지 관리자:** [Obtainium](https://obtainium.imranr.dev)(자동 업데이트를 위해 GitHub Releases를 추적함).

## Obtainium으로 설치

1. 기기에 [Obtainium](https://obtainium.imranr.dev)을 설치합니다.
2. [Obtainium에 Shrimply Tumbleweed 추가](https://apps.obtainium.imranr.dev/redirect?r=obtainium://app/%7B%22id%22%3A%22dev.shrimply.app%22%2C%22url%22%3A%22https%3A%2F%2Fgithub.com%2Fsoirihiroka%2Fshrimply%22%2C%22author%22%3A%22soirihiroka%22%2C%22name%22%3A%22Shrimply%22%2C%22additionalSettings%22%3A%22%7B%5C%22includePrereleases%5C%22%3Afalse%2C%5C%22fallbackToOlderReleases%5C%22%3Atrue%2C%5C%22includeZips%5C%22%3Atrue%2C%5C%22apkFilterRegEx%5C%22%3A%5C%22shrimply-android-arm64%5C%22%2C%5C%22versionDetection%5C%22%3Afalse%2C%5C%22sortMethodChoice%5C%22%3A%5C%22date%5C%22%7D%22%7D)를 열고 **추가**를 탭하여 `main`의 롤링 빌드를 설치합니다.
3. 선택적으로 [Obtainium에 Shrimply Dev 추가](https://apps.obtainium.imranr.dev/redirect?r=obtainium://app/%7B%22id%22%3A%22dev.shrimply.app.dev%22%2C%22url%22%3A%22https%3A%2F%2Fgithub.com%2Fsoirihiroka%2Fshrimply%22%2C%22author%22%3A%22soirihiroka%22%2C%22name%22%3A%22Shrimply%20Dev%22%2C%22additionalSettings%22%3A%22%7B%5C%22includePrereleases%5C%22%3Atrue%2C%5C%22fallbackToOlderReleases%5C%22%3Atrue%2C%5C%22includeZips%5C%22%3Atrue%2C%5C%22apkFilterRegEx%5C%22%3A%5C%22shrimply-dev-android-arm64%5C%22%2C%5C%22versionDetection%5C%22%3Afalse%2C%5C%22sortMethodChoice%5C%22%3A%5C%22date%5C%22%7D%22%7D)를 열어 `dev`의 활성 개발 빌드를 함께 설치할 수 있습니다(`dev.shrimply.app.dev`).

### 수동 APK

또는 [GitHub Releases](https://github.com/soirihiroka/shrimply/releases)에서 `shrimply-android-arm64.zip`(Tumbleweed) 또는 `shrimply-dev-android-arm64.zip`(Dev)을 다운로드하고 내부의 `.apk` 압축을 풀어 직접 설치합니다.

## 파일 및 저장소

시스템 문서 선택기를 통해 미디어를 열어 사본을 가져오세요. 저장된 프로젝트와
내보낸 렌더 파일은 Android **Files** 앱에 표시됩니다.
