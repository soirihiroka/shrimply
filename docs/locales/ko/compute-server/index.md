# 작동 방식

컴퓨트 서버(`compute-server/src/main.py`)는 MessagePack 페이로드와 스트리밍 이벤트(`queued`, `progress`, `result`, `error`; 프로토콜 4.1)를 사용하여 HTTP를 통해 편집기 프로세스 외부에서 ML 및 비전 워크로드를 실행합니다.

## 엔드포인트

| 엔드포인트 | 용도 | 장치 |
| --- | --- | --- |
| `GET /` | 서버 상태, 프로토콜 버전, 기능, Torch 장치 및 부하 | — |
| `GET /tts/models`, `/pneuma/models`, `/video-generation/models` | 사용 가능한 모델 카탈로그 | — |
| `PUT /compute/device?device=<id>` | 활성 장치 선택 (`cpu`, `cuda:0`, …) | — |
| `PUT /compute/jobs/{job_id}/heartbeat`, `DELETE /compute/jobs/{job_id}` | 작업 연결 유지(keepalive) 및 취소 (`Shrimply-Job-ID` UUID 헤더로 매칭) | — |
| `POST /transcriptions` | 음성-텍스트 변환 (Parakeet, Qwen3 ASR, Whisper, Distil-Whisper); 16 kHz 세그먼트 인덱스 | CUDA 또는 CPU |
| `POST /speech` | 텍스트-음성 변환 (Qwen3 TTS, IndexTTS 2 / 2.5); WAV 반환 | CUDA 또는 CPU |
| `POST /pneuma/conversions` | 음성 변환 (Pneuma, 로컬 `.safetensors`/`.pth` 가중치); WAV 반환 | CUDA 또는 CPU |
| `POST /ocr` | 단일 PNG에서 미리보기 텍스트 인식 (`PP-OCRv6-small`) | CUDA 또는 CPU |
| `POST /sam2/analyses` | 프레임 아카이브에서 비디오 세그멘테이션 (SAM 2.1) | CUDA 또는 CPU |
| `POST /3dtracking/analyses` | 프레임 아카이브에서 3D 카메라 트래킹 (COLMAP, VGGT-SLAM) | COLMAP: CUDA/CPU; VGGT-SLAM: CUDA |
| `POST /video-generations` | 비디오 생성 (MiniMax H3, Wan 2.1 / 2.2) | CUDA 전용 |

## 미디어 형식 및 제한

오디오 엔드포인트는 인코딩된 오디오(`{kind: "encoded", data: <bytes>}`, PyAV/FFmpeg로 디코딩) 또는 인터리브 리틀 엔디언 float32 PCM(`{kind: "pcm", data: <bytes>, sample_rate, channels}`)을 허용합니다. 이미지는 Pillow 래스터 디코더를 사용합니다(EXIF 방향에 따라 RGB로 변환되며, EPS, PDF, PSD 및 WMF는 거부됩니다).

- **오디오:** 디코딩 제한 512 MiB; 전사(transcription) 업로드 제한 512 MiB; TTS(참조 오디오 최대 15초) 및 음성 변환 업로드 제한 64 MiB.
- **OCR:** 최대 64 MiB 및 35,389,440픽셀의 PNG.
- **비디오 생성:** 참조 항목당 256 MiB, 총 미디어 합계 512 MiB.
- **프레임 아카이브:** 아카이브 최대 8 GiB(SAM 2: 1024×1024 프레임, 프레임당 16 MiB; 3D 트래킹: JPEG 프레임당 64 MiB).

AGPL 및 모델 가중치 약관은 [라이선스](licenses.md)를 참조하세요.
