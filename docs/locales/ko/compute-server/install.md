# 컴퓨트 서버 설치

로컬 또는 원격 Linux 머신에서 음성, OCR, 세그멘테이션, 3D 트래킹, 비디오 생성 등 Shrimply의 추론 워크로드를 실행하세요.

## Docker Compose로 실행

x86-64 Linux에서 Compose가 포함된 Docker를 설치하세요. GPU 액세스에는 NVIDIA Container Toolkit과 [Docker Compose 2.30.0 이상](https://docs.docker.com/reference/compose-file/container-spec/#gpus)이 필요합니다.

[`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)을 별도의 디렉터리에 저장하세요:

```docker-compose
name: server

services:
  server:
    image: ghcr.io/soirihiroka/shrimply-compute:${SHRIMPLY_SERVER_TAG:-dev}
    gpus: all
    network_mode: host
    volumes:
      - ./.docker/huggingface:/root/.cache/huggingface
      - ./.docker/pneuma/models:/app/models
    healthcheck:
      test: curl -fso /dev/null http://localhost:8787/
      interval: 10s
      timeout: 3s
      retries: 3
      start_period: 5m
```

서버를 시작하세요:

```console
$ docker compose up -d
```

모델은 처음 사용할 때 다운로드됩니다. Compose는 Hugging Face 캐시를 `compose.yaml`과 같은 위치의 `.docker/huggingface`에 저장합니다. 로컬 음성 변환 모델(`.safetensors` 또는 `.pth`)은 `.docker/pneuma/models`에 위치합니다.

### GPU 및 CPU

Compose는 기본적으로 **CUDA 12.6** 이미지를 사용합니다. Turing 이상의 NVIDIA GPU와 호환 드라이버 환경에서 **CUDA 13.0**을 사용하려면 다음을 실행하세요:

```console
$ SHRIMPLY_SERVER_TAG=dev-cuda13 docker compose up -d
```

CPU 전용으로 사용하려면 `compose.yaml`에서 `gpus: all`을 제거하세요. 비디오 생성 및 VGGT-SLAM 카메라 트래킹은 CUDA가 필요하며, 음성, OCR, 세그멘테이션 및 COLMAP 트래킹은 CPU에서도 실행할 수 있습니다.

## Shrimply 연결

**설정 → 서버 → 추론 서버**에서 `http://127.0.0.1:8787` 또는 원격 호스트의 URL을 추가한 다음, **컴퓨트(Compute)** 아래에서 장치를 선택하세요.

Compose는 호스트 네트워킹을 사용합니다. 컴퓨트 API에는 내장 인증 기능이 없으므로 신뢰할 수 있는 클라이언트로만 액세스를 제한하세요.

요청 수명 주기, 기능 및 제한 사항은 [작동 방식](index.md)을, AGPL 및 모델 가중치 약관은 [라이선스](licenses.md)를 참조하세요.
