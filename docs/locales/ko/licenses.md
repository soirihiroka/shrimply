# 라이선스

Shrimply는 GNU General Public License 버전 3 이상에 따라 라이선스가 부여된 자유 소프트웨어입니다. 연산 서버는 GNU Affero General Public License 버전 3 이상에 따라 별도로 라이선스가 부여됩니다.

일부 선택적 기능 및 GPU 백엔드는 별도의 라이선스 약관이 적용되는 벤더 SDK, 런타임 또는 모델 가중치에 의존합니다. 이러한 약관은 서드파티 구성 요소에 적용되며 Shrimply의 GPL 또는 AGPL 라이선스로 대체되지 않습니다.

## 비자유 SDK 및 코덱 약관

| 구성 요소 | 약관 |
| --- | --- |
| NVIDIA GPU 인터페이스 | GPU 가속 기능은 NVIDIA의 [CUDA Toolkit 및 디스플레이 드라이버](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk), [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk)를 사용합니다. 해당 기능을 빌드하거나 사용하기 전에 NVIDIA의 약관을 확인하세요. |
| RED R3D 및 Blackmagic RAW | 코덱 워커 및 IPC 크레이트는 MIT 라이선스가 적용됩니다. 각 벤더 SDK와 재배포 가능 런타임에는 자체 약관이 유지됩니다: [RED R3D SDK 라이선스 계약](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) 및 [Blackmagic RAW SDK 계약](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). 설정 방법은 [비자유 코덱](editor/integrations/nonfree-codecs.md)을 참조하세요. |
| FDK AAC | 선택적 FDK AAC 빌드에는 [FDK AAC 라이선스](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE)에 따른 별도의 고지, 소스 공개 및 특허 요구 사항이 적용됩니다. 표준 Shrimply 내보내기에서는 대신 자유 Shrimply AAC 라이브러리를 링크합니다. |

## 기타 구성 요소 라이선스

- **연산 서버:** [연산 서버 라이선스](compute-server/licenses.md)에서는 AGPLv3, MiniMax H3, IndexTTS, VGGT-1B 및 기타 다운로드된 모델 가중치를 다룹니다.
- **Ebi:** [번들 아트워크 및 글꼴](ebi/development.md#bundled-artwork-and-fonts)에서는 Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX 및 KaTeX 수식 글꼴을 다룹니다.

전체 약관은 저장소의 [메인 라이선스](https://github.com/soirihiroka/shrimply/blob/main/LICENSE), [연산 서버 라이선스](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE), [서드파티 고지 사항](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)을 참조하세요.
