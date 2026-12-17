# 라이선스

Shrimply는 GNU General Public License 버전 3 이상에 따라 라이선스가 부여된
자유 소프트웨어입니다. [컴퓨트 서버](servers/compute-server.md)는 GNU Affero
General Public License 버전 3 이상에 따라 별도로 라이선스가 부여됩니다.

선택적 GPU 백엔드, 코덱 및 다운로드된 모델 가중치에는 자체 라이선스 약관이
적용되며, 이러한 약관은 해당 서드파티 구성 요소에 적용되고 Shrimply의 GPL 또는
AGPL 라이선스로 대체되지 않습니다.

## 비자유 SDK 및 코덱 약관

| 구성 요소 | 약관 |
| --- | --- |
| NVIDIA GPU 인터페이스 | GPU 가속 기능은 NVIDIA의 [CUDA Toolkit 및 디스플레이 드라이버](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk), [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk)를 사용합니다. 해당 기능을 빌드하거나 사용하기 전에 NVIDIA의 약관을 확인하세요. |
| RED R3D 및 Blackmagic RAW | 코덱 워커 및 IPC 크레이트는 MIT 라이선스가 적용됩니다. 각 벤더 SDK와 재배포 가능 런타임에는 자체 약관이 유지됩니다: [RED R3D SDK 라이선스 계약](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) 및 [Blackmagic RAW SDK 계약](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). 설정 방법은 [비자유 코덱](editor/integrations/nonfree-codecs.md)을 참조하세요. |
| FDK AAC | 선택적 FDK AAC 빌드에는 [FDK AAC 라이선스](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE)에 따른 별도의 고지, 소스 공개 및 특허 요구 사항이 적용됩니다. 표준 Shrimply 내보내기에서는 대신 자유 Shrimply AAC 라이브러리를 링크합니다. |

## 컴퓨트 서버 및 모델 가중치

컴퓨트 서버 자체는 GNU Affero General Public License 버전 3 이상에 따라
라이선스가 부여됩니다([compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)).
다운로드된 서드파티 모델 가중치에는 각자의 라이선스 계약이 유지됩니다:

<a id="minimax-h3-license"></a>

### MiniMax H3

MiniMax H3 비디오 생성 가중치에는 **MiniMax H3 Community License Agreement**가
적용됩니다. 사용은 적용 대상 지역(유럽 연합, 영국, 대한민국 및 미국 제외)으로
제한되며, 사용, 배포 및 상업적 이용에 대한 추가 제한 사항이 있습니다. 모델을
다운로드하기 전에 [원본 MiniMax H3 라이선스](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)를
읽어보세요.

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 및 2.5에는 **bilibili Model Use License Agreement**가 적용됩니다.
모델을 다운로드하기 전에 라이선스 약관을 읽어보세요:

- [원본 IndexTTS 라이선스](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Shrimply에 포함된 사본](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

VGGT_SPARK 및 VGGT-1B 모델 가중치는 **Creative Commons Attribution-NonCommercial
4.0 International (CC BY-NC 4.0)**에 따라 라이선스가 부여됩니다.

### 기타 모델 및 고지 사항

SAM 2.1 (Apache 2.0), PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause),
VGGT-SLAM (BSD 2-Clause), SALAD (GPLv3), Wan([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers))을 포함한
추가 모델 가중치 및 종속성은
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md)에
나열되어 있습니다.

## Ebi 번들 아트워크 및 글꼴

Ebi는 오픈 소스 라이선스 하에 서드파티 아이콘 카탈로그와 수식 글꼴을 번들로
포함합니다. Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX 및
KaTeX 글꼴 고지 링크는 [Ebi 개발](ebi/development.md#bundled-artwork-and-fonts)을
참조하고, 전체 약관은 저장소의
[메인 라이선스](https://github.com/soirihiroka/shrimply/blob/main/LICENSE) 및
[서드파티 고지 사항](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)을
참조하세요.
