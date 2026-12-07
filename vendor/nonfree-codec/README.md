# Nonfree codec workers

Shrimply and native Ebi can open local Blackmagic RAW and RED files through a separately built codec worker on Linux, macOS, and Windows. The apps keep their ordinary FFmpeg path and build without the vendor SDKs. The worker’s SDK adapters and the shared [iceoryx2 transport](codec-ipc) use the MIT license. The standard exporter links the free [Shrimply AAC library](../libcodec).

## Build

```sh
make -C vendor/nonfree-codec worker
make -C vendor/nonfree-codec braw BRAW_HEADERS=/path/to/Blackmagic-RAW-SDK/Include
make -C vendor/nonfree-codec red RED_SDK=/path/to/RED-R3D-SDK
```

Use the native toolchain for the app architecture. On Windows, run GNU Make with Bash and the Visual Studio tools on `PATH`. The build selects the RED x64 or ARM64 libraries using `VSCMD_ARG_TGT_ARCH`. The Rust MSVC target and LLVM `libclang` must be available to the worker build.

For RED R3D SDK 9.2.1, set `RED_SDK` to the extracted `R3DSDKv9_2_1` directory. Set `R3DSDK_DIR` to the absolute path of `Redistributable/linux`, `Redistributable/mac`, or `Redistributable/win`, depending on the platform.

For Blackmagic RAW, set `BRAW_HEADERS` to the SDK 6 `Include` directory for the target platform. On Windows the build uses MIDL to generate `BlackmagicRawAPI.h` from the SDK’s IDL when needed. Set `BRAW_RUNTIME_DIR` to the absolute path of the directory containing `libBlackmagicRawAPI.so` on Linux, `BlackmagicRawAPI.framework` on macOS, or `BlackmagicRawAPI.dll` on Windows.

On Linux with the CUDA toolkit installed, `make -C vendor/nonfree-codec red red-cuda RED_SDK=/path/to/R3DSDKv9_2_1` adds the optional NVIDIA adapter. Set `NVCC` if the toolkit is outside `PATH` or requires a specific host compiler. Keep both RED adapters beside the worker.

Set `SHRIMPLY_RED_WORKER` or `SHRIMPLY_BRAW_WORKER` to the absolute path of `target/nonfree-codec/shrimply-red-worker` or `target/nonfree-codec/shrimply-braw-worker`. Add `.exe` on Windows. Keep the adapter beside its worker. Video assets go through the regular native decoder. The adapters expose the main video track. Audio uses the standard application path when FFmpeg can demux it from the original clip.

`make -C vendor/nonfree-codec fdk` builds a separate LGPL-only FFmpeg library set against the installed FDK AAC development package. The FDK build exposes AAC decoding and encoding via FFmpeg’s FFI. The worker does not yet route AAC packets to that library set.

## Frame delivery

Each open vendor clip gets a process for its codec. RAW workers have a separate lifetime from the editor’s temporal hardware decoder pool. The worker publishes decoded RGB48 frames as loaned iceoryx2 samples. The app attaches the sample to its existing reference-counted FFmpeg frame, and releasing that frame returns the loan. The control pipe carries only frame ordinals, metadata and completion signals. Seeking uses the SDK’s frame index and rational source timing.

For CPU output, the consumer reads shared memory without copying the frame. RED decodes into the loan directly. The BRAW adapter copies the SDK-rendered image into the loan once. [iceoryx2 loaned samples](https://docs.rs/iceoryx2/latest/iceoryx2/port/publisher/struct.Publisher.html)

On Linux with the CUDA adapter and a compatible NVIDIA renderer, RED decompresses and debayers on the GPU. The app allocates the destination on the renderer's CUDA device and sends the worker a CUDA IPC handle. The worker matches the adapter UUID, writes RGBA16 on the GPU, and acknowledges completion after synchronizing its stream and closing the imported handle. The app retains the frame through the Vulkan transfer. The preview converts to RGBA8 on the GPU. Unsupported RED clips and software consumers use the iceoryx2 CPU path. Blackmagic RAW currently uses the CPU frame transport. [Chromium SharedImage video transport](https://chromium.googlesource.com/chromium/src/media/+/aa0df145796f4d8c147afa0b7816b5499793bfbd/mojo/mojom/video_frame_mojom_traits.cc) · [CUDA IPC](https://docs.nvidia.com/cuda/cuda-c-programming-guide/#interprocess-communication)

## Distribution

The worker code is [MIT licensed](LICENSE) and provided as is. Each SDK and runtime keeps its own terms. Blackmagic allows redistribution of designated API libraries with SDK-based applications under §1.1(d). FDK’s software license has separate notice, source-availability and patent requirements. [Blackmagic SDK agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2) · [FDK AAC license](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE)

`make -C vendor/nonfree-codec package-braw` stages a Linux worker with the runtime files in `BRAW_REDISTRIBUTABLES` and the SDK agreement in `BRAW_LICENSE`. Point `BRAW_REDISTRIBUTABLES` at a directory containing only the redistributable libraries designated in the SDK. When running the packaged worker, set `BRAW_RUNTIME_DIR` to the absolute path of its `BlackmagicRawAPI` directory.

Keep the RED SDK ZIP, headers, static libraries, documentation, and sample source in the internal build environment. RED permits shipping the designated runtime libraries in their original form alongside a qualifying developer program under a RED-compliant end-user agreement. Install those libraries in a private directory used only by that program. [RED SDK agreement, §§1.4, 1.9, and 2](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement)

### Downloadable codec binaries

The Linux x86-64 Flatpak, Apple Silicon macOS app, and Windows x86-64 ZIP ship the RED worker. Settings → Integrations → Nonfree Codecs offers the RED R3D download. Accept the agreement to install it, then use the switch to enable or disable decoding for new clips. The archive contains the adapter and its runtime libraries. macOS stores the add-on under `~/Library/Application Support/shrimply/codecs` and Windows uses `%LOCALAPPDATA%\shrimply\codecs`.

The [Nonfree codec binaries workflow](../../.github/workflows/nonfree-codecs.yml) builds RED on GitHub-hosted Linux x86-64 runners when this package changes. Set `RED_CODEC_EULA` to the publisher's approved plain-text agreement. From **Run workflow**, choose **publish-red** for an on-demand release. This operation checks prerequisites before starting the build. **verify** builds for internal verification.

The installer reads `r3d.json`, `r3d-macos-arm64.json`, or `r3d-windows-x86_64.json` from the [Shrimply Nonfree Codecs release](https://github.com/soirihiroka/shrimply/releases/tag/nonfree-codecs-v1). CI uploads each checksum-named ZIP before updating its catalog, then downloads both from the public URLs used by Shrimply to verify their contents. The release tag stays stable for existing installations.

The RED build downloads and checks SDK 9.2.1 using the `RED_SDK_URL` secret. CI restores encrypted archives using the `NONFREE_SDK_CACHE_KEY` secret, then verifies the SDK checksums after decryption.

For a local package build, set `RED_EULA` or `BRAW_EULA` to a local text file and run `bash vendor/nonfree-codec/build-release.sh OUTPUT_DIRECTORY` with Python 3.11 or later. RED uses GNOME SDK 51 on Linux, Xcode on Apple Silicon, and Visual Studio x64 in Git Bash on Windows. Set `BRAW_HEADERS` and `BRAW_REDISTRIBUTABLES` to local SDK directories for the Linux Blackmagic package. The local SDK cache is `${XDG_CACHE_HOME:-$HOME/.cache}/shrimply/vendor-sdk`. To include RED's Linux CUDA IPC adapter, set `NVCC` to a CUDA compiler with a host toolchain compatible with the Flatpak runtime, or set `RED_CUDA_ADAPTER` to an adapter already built with that toolchain.
