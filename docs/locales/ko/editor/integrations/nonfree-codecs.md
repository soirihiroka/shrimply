# 비자유 코덱

Linux, macOS 및 Windows 데스크톱 빌드에서는 독점 벤더 SDK를 기본 편집기 바이너리에 포함하지 않고도 격리된 워커 프로세스를 통해 로컬 RED R3D(`.r3d`) 및 Blackmagic RAW(`.braw`) 영상을 디코딩할 수 있습니다.

## 형식별 설정

| 형식 | 지원 환경 | 설정 |
| --- | --- | --- |
| RED R3D (`.r3d`) | Linux x86-64 Flatpak, Apple Silicon macOS 앱, Windows x86-64 빌드 | **설정 → 연동 → 비자유 코덱**을 열어 벤더 라이선스 계약을 검토하고 어댑터 및 런타임 라이브러리를 다운로드한 다음, 새 클립에 대한 디코딩을 켜세요. |
| Blackmagic RAW (`.braw`) 및 사용자 지정 빌드 | 소스 빌드 | 벤더 SDK를 기준으로 워커와 벤더 어댑터를 빌드한 다음, `SHRIMPLY_BRAW_WORKER` 또는 `SHRIMPLY_RED_WORKER`가 워커 실행 파일을 가리키도록 설정하세요. SDK 버전 및 빌드 플래그는 [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec)를 참조하세요. |

벤더 SDK 및 런타임 라이선스 약관은 [라이선스](../../licenses.md#nonfree-sdk-and-codec-terms)를 참조하세요.
