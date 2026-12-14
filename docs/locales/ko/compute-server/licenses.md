# 컴퓨트 서버 라이선스

컴퓨트 서버 자체는 GNU Affero General Public License 버전 3 이상에 따라 라이선스가 부여됩니다. 자세한 내용은 [compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)를 참조하세요.

GPU 가속은 NVIDIA의 [CUDA Toolkit 및 디스플레이 드라이버](https://docs.nvidia.com/cuda/eula/)를 기반으로 합니다. 또한 서버는 필요에 따라 서드파티 모델 가중치를 다운로드합니다. 해당 가중치에는 각자의 라이선스 약관이 적용되며 서버의 AGPL 라이선스 적용 대상이 아닙니다.

## 제한된 모델 라이선스

<a id="minimax-h3-license"></a>

### MiniMax H3

MiniMax H3 비디오 생성 가중치에는 **MiniMax H3 Community License Agreement**가 적용됩니다. 사용은 유럽 연합, 영국, 대한민국 및 미국을 제외한 적용 대상 지역(Applicable Territory)으로 제한되며, 사용, 배포 및 상업적 이용에 대한 추가 제한 사항이 있습니다. 모델을 다운로드하기 전에 [원본 MiniMax H3 라이선스](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)를 읽어보세요.

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 및 2.5에는 **bilibili Model Use License Agreement**가 적용됩니다. 모델을 다운로드하기 전에 라이선스 약관을 읽어보세요:

- [원본 IndexTTS 라이선스](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Shrimply에 포함된 사본](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

VGGT_SPARK 및 VGGT-1B 모델 가중치는 **Creative Commons Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)**에 따라 라이선스가 부여됩니다.

## 기타 번들 모델 및 고지 사항

SAM 2.1 (Apache 2.0), PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause), SALAD (GPLv3), Wan([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers), [Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers))을 포함한 추가 모델 가중치 및 종속성은 [compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md)에서 확인할 수 있습니다.
