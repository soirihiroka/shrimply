# Linux

## 요구 사항

* x86_64 Linux (Fedora 44 또는 동등한 배포판).
* **GPU**: Vulkan 1.3 드라이버. 하드웨어 비디오 디코딩/인코딩은 NVIDIA에서 NVDEC/NVENC를, AMD(Mesa RADV/RadeonSI) 및 Intel에서 VA-API를 사용합니다.
* **오디오**: **PipeWire** 또는 **PulseAudio** (ALSA 단독 환경은 지원되지 않습니다).

## 설치

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-nori.flatpakref
```

수동 Flatpak 번들(`shrimply-nori-x86_64.flatpak`)도 [GitHub Releases](https://github.com/soirihiroka/shrimply/releases)에서 다운로드할 수 있습니다.

## GPU 선택

자동 선택은 NVDEC, VA-API, 소프트웨어 비디오 디코딩 순서로 시도합니다. 특정 Vulkan 어댑터를 선택하려면 **설정 → 성능 → 가속 장치**를 설정하고 다시 시작하거나, `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`을 설정하세요. 하드웨어 비디오 백엔드를 필수로 사용하려면 `SHRIMPLY_GPU=nvdec` 또는 `SHRIMPLY_GPU=vaapi`를 설정하세요.

Intel Xe 이상 GPU에서 3D 레이 트레이싱 디노이징을 사용하려면 Open Image Denoise용 Intel Level Zero GPU 드라이버를 설치하세요.
