# Linux

## 요구 사항

- **OS:** x86-64 Linux (Fedora 44 또는 동등한 배포판).
- **GPU:** Vulkan 1.3 드라이버 (NVIDIA에서는 NVDEC/NVENC, AMD(Mesa RADV/RadeonSI) 및 Intel에서는 VA-API 사용).
- **오디오:** PipeWire 또는 PulseAudio (ALSA 단독 환경은 지원되지 않습니다).
- **패키지 관리자:** [Flatpak](https://flatpak.org).

## Flatpak으로 설치

사용자 계정에 Shrimply Tumbleweed(`main`의 롤링 빌드)를 설치합니다:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-tumbleweed.flatpakref
```

Tumbleweed와 함께 Shrimply Dev(`dev`의 활성 개발 빌드)를 설치하려면:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-dev.flatpakref
```

최신 빌드로 업데이트하려면:

```console
$ flatpak update dev.shrimply.Shrimply dev.shrimply.Shrimply.Dev
```

### 수동 번들

독립 실행형 `shrimply-x86_64.flatpak`(Tumbleweed) 및 `shrimply-dev-x86_64.flatpak`(Dev) 번들도 [GitHub Releases](https://github.com/soirihiroka/shrimply/releases)에서 다운로드할 수 있습니다.

## GPU 선택

Shrimply는 자동으로 NVDEC, VA-API, 소프트웨어 비디오 디코딩 순서로 시도합니다.
특정 Vulkan 어댑터를 선택하려면 **설정 → 성능 → 가속 장치**를 변경하고 다시
시작하거나 `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`을 설정하세요.
하드웨어 디코딩을 필수로 사용하려면 `SHRIMPLY_GPU=nvdec` 또는
`SHRIMPLY_GPU=vaapi`를 설정하세요.

Intel Xe 이상 GPU에서 3D 레이 트레이싱 디노이징을 사용하려면 Open Image
Denoise용 Intel Level Zero GPU 드라이버를 설치하세요.
