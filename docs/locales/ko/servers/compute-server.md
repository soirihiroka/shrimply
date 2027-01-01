# 컴퓨트 서버

로컬 또는 원격 x86-64 Linux 머신에서 Shrimply의 음성, OCR, 비디오 분할, 3D
카메라 추적 및 비디오 생성 모델을 실행합니다. 에디터 UI에서는 컴퓨트 서버가
**설정 → 서버 → 추론 서버** 아래에 표시됩니다.

## Docker Compose로 실행

x86-64 Linux에 Compose가 포함된 Docker를 설치하세요. GPU 가속에는 NVIDIA
Container Toolkit과
[Docker Compose 2.30.0 이상](https://docs.docker.com/reference/compose-file/container-spec/#gpus)이
필요합니다.

[`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)을
별도 디렉터리에 저장합니다.

```docker-compose
name: server

services:
  server:
    image: ghcr.io/soirihiroka/shrimply-compute:${SHRIMPLY_SERVER_TAG:-tumbleweed}
    gpus: all
    network_mode: host
    environment:
      SHRIMPLY_SERVER_PORT: ${SHRIMPLY_SERVER_PORT:-27487}
    volumes:
      - ./.docker/huggingface:/root/.cache/huggingface
      - ./.docker/pneuma/models:/app/models
    healthcheck:
      test: curl -fso /dev/null http://localhost:$${SHRIMPLY_SERVER_PORT}/
      interval: 10s
      timeout: 3s
      retries: 3
      start_period: 5m
```

컨테이너를 시작합니다.

```console
$ docker compose up -d
```

모델은 처음 사용할 때 `compose.yaml` 옆의 `.docker/huggingface`로 다운로드됩니다.
로컬 Pneuma 음성 변환 가중치(`.safetensors` 또는 `.pth`)는
`.docker/pneuma/models`에 배치하세요.

### GPU 및 CPU 이미지

- - CUDA 12.6이 기본 이미지입니다(`tumbleweed`, 또는 Dev 채널의 경우 `dev`).
- CUDA 13.0(호환 드라이버가 설치된 Turing 이상 NVIDIA GPU용):

```console
$ SHRIMPLY_SERVER_TAG=tumbleweed-cuda13 docker compose up -d
```

- `compose.yaml`에서 `gpus: all`을 제거하세요. 음성, OCR, SAM 2 분할, COLMAP
  카메라 추적은 CPU에서 실행되며, 비디오 생성과 VGGT-SLAM에는 CUDA가 필요합니다.

## Shrimply 연결

1. **설정 → 서버 → 추론 서버**를 열고 `http://127.0.0.1:27487`(또는 원격 호스트
   URL)을 추가합니다.
2. **컴퓨트(Compute)** 아래에서 활성 장치(`cuda:0`, `cpu` 등)를 선택합니다.

Compose는 호스트 네트워킹을 사용하며 서버에는 내장 인증이 없으므로 `27487`
포트는 신뢰할 수 있는 클라이언트로만 제한하거나 인증된 프록시 뒤에 배치하세요.

## 지원 워크로드

에디터에서 각 도구를 사용하는 방법은 [로컬 AI](../editor/integrations/local-ai.md)를,
AGPLv3 및 모델 가중치 약관은
[라이선스](../licenses.md#compute-server-and-model-weights)를 참고하세요.

| 에디터 도구 | 모델 | 장치 |
| --- | --- | --- |
| 받아쓰기(음성-텍스트 자막) | Parakeet, Qwen3 ASR, Whisper, Distil-Whisper | CUDA 또는 CPU |
| 텍스트 음성 변환 및 음성 생성 | Qwen3 TTS, IndexTTS 2 / 2.5 | CUDA 또는 CPU |
| 음성 변경 오디오 모디파이어 | Pneuma(로컬 `.safetensors` / `.pth` 가중치) | CUDA 또는 CPU |
| 일시 정지 미리보기 텍스트 선택(OCR) | PP-OCRv6-small | CUDA 또는 CPU |
| Segment Anything 2 래스터 모디파이어 | SAM 2.1 (Tiny, Small, Base+, Large) | CUDA 또는 CPU |
| 3D 클립의 3D 카메라 추적 | COLMAP(CUDA 또는 CPU), VGGT-SLAM(CUDA 전용) | CUDA 또는 CPU |
| 비디오 생성 클립 | MiniMax H3, Wan 2.1 / 2.2 | CUDA 전용 |
