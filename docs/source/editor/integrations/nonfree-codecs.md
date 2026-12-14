# Nonfree Codecs

Linux, macOS, and Windows builds can open local RED R3D (`.r3d`) and
Blackmagic RAW (`.braw`) clips through an isolated codec worker process and a
matching vendor adapter. The editor keeps its standard FFmpeg path and builds
without the vendor SDKs.

## RED R3D and Blackmagic RAW

| Format | Availability | Setup |
| --- | --- | --- |
| RED R3D (`.r3d`) | Linux x86-64 Flatpak, Apple Silicon macOS app, Windows x86-64 ZIP | Ships with the worker binary. Open **Settings → Integrations → Nonfree Codecs** to review the end-user agreement and download the adapter and runtime libraries, then toggle decoding on or off for new clips. |
| Blackmagic RAW (`.braw`) and custom builds | Source build | Build the worker and vendor adapters with the vendor SDKs, then point `SHRIMPLY_BRAW_WORKER` or `SHRIMPLY_RED_WORKER` at the worker executable. See [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) for build flags, SDK versions, and packaging details. |

## Frame transport

Each open RAW clip runs in its own worker process. Decoded RGB48 CPU frames are
transferred through shared memory using loaned iceoryx2 samples without extra
copies. On Linux with the optional CUDA adapter and a compatible NVIDIA
renderer, RED clips can decompress and debayer directly on the GPU via CUDA IPC
and transfer to Vulkan.

For vendor SDK and runtime license terms, see
[Licenses](../../licenses.md#nonfree-sdk-and-codec-terms).
