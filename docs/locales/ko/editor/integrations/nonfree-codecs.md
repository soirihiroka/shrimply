# 비자유 코덱

Linux, macOS 및 Windows 빌드에서는 격리된 코덱 워커 프로세스와 일치하는 벤더 어댑터를 통해 로컬 RED R3D(`.r3d`) 및 Blackmagic RAW(`.braw`) 클립을 열 수 있습니다. 편집기는 표준 FFmpeg 경로를 유지하며 벤더 SDK 없이 빌드됩니다.

## RED R3D 및 Blackmagic RAW

| 형식 | 지원 환경 | 설정 |
| --- | --- | --- |
| RED R3D (`.r3d`) | Linux x86-64 Flatpak, Apple Silicon macOS 앱, Windows x86-64 ZIP | 워커 바이너리가 함께 제공됩니다. **설정 → 통합 → 비자유 코덱**을 열어 최종 사용자 계약(EULA)을 검토하고 어댑터 및 런타임 라이브러리를 다운로드한 다음, 새 클립에 대한 디코딩을 켜거나 끄세요. |
| Blackmagic RAW (`.braw`) 및 사용자 지정 빌드 | 소스 빌드 | 벤더 SDK로 워커와 벤더 어댑터를 빌드한 다음, `SHRIMPLY_BRAW_WORKER` 또는 `SHRIMPLY_RED_WORKER`가 워커 실행 파일을 가리키도록 설정하세요. 빌드 플래그, SDK 버전 및 패키징 세부 정보는 [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec)를 참조하세요. |

## 프레임 전송

열려 있는 각 RAW 클립은 자체 워커 프로세스에서 실행됩니다. 디코딩된 RGB48 CPU 프레임은 추가 복사 없이 대여된 iceoryx2 샘플을 사용하여 공유 메모리를 통해 전송됩니다. 선택적 CUDA 어댑터와 호환되는 NVIDIA 렌더러가 있는 Linux에서는 RED 클립이 CUDA IPC를 통해 GPU에서 직접 압축 해제 및 디베이어링한 후 Vulkan으로 전송할 수 있습니다.

벤더 SDK 및 런타임 라이선스 약관은 [라이선스](../../licenses.md#nonfree-sdk-and-codec-terms)를 참조하세요.
