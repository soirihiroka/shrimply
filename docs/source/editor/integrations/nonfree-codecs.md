# Nonfree Codecs and Licenses

Shrimply itself is free software licensed under the GNU General Public License,
version 3 or later. Optional camera RAW support and some GPU features rely on
vendor SDKs or runtimes with separate, nonfree license terms. Those terms apply
to the vendor components and are not replaced by Shrimply's GPL license.

## RED R3D and Blackmagic RAW

Linux, macOS, and Windows builds can open local `.r3d` and `.braw` clips
through an isolated codec worker process and a matching vendor adapter. The
editor keeps its standard FFmpeg path and builds without the vendor SDKs.

- **RED R3D (`.r3d`)**: The Linux x86-64 Flatpak, Apple Silicon macOS app, and
  Windows x86-64 ZIP ship the worker binary. Open **Settings → Integrations →
  Nonfree Codecs** to review the end-user agreement and download the RED R3D
  adapter and runtime libraries, then toggle decoding on or off for new clips.
- **Blackmagic RAW (`.braw`) and custom builds**: Build the worker and vendor
  adapters from source with the vendor SDKs, then point `SHRIMPLY_BRAW_WORKER`
  or `SHRIMPLY_RED_WORKER` at the worker executable. See
  [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec)
  for build flags, SDK versions, and packaging details.

### Frame transport

Each open RAW clip runs in its own worker process. Decoded RGB48 CPU frames are
transferred through shared memory using loaned iceoryx2 samples without extra
copies. On Linux with the optional CUDA adapter and a compatible NVIDIA
renderer, RED clips can decompress and debayer directly on the GPU via CUDA IPC
and transfer to Vulkan.

## Vendor SDK and GPU licenses

- **NVIDIA GPU interfaces**: GPU-accelerated features use NVIDIA's
  [CUDA Toolkit and display driver](https://docs.nvidia.com/cuda/eula/),
  [OptiX SDK](https://developer.nvidia.com/designworks/optix/download),
  [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk), and
  [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk). Review
  NVIDIA's terms before building or using those features.
- **RED and Blackmagic SDKs**: The codec worker and IPC crate are MIT licensed,
  while each vendor SDK and redistributable runtime keeps its own terms:
  [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement)
  and [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2).
- **FDK AAC**: Optional FDK AAC builds carry separate notice,
  source-availability, and patent requirements under the
  [FDK AAC license](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE).
  Standard Shrimply exports link the free Shrimply AAC library instead.

For Shrimply's main license and third-party notices, see
[Licenses](../../licenses.md).
