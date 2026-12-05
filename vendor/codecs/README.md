# Optional codec package

The package runs as a separate process. Shrimply and native Ebi pass local file paths to `shrimply-codecs` and read the resulting media through their normal import paths. The main builds require no proprietary SDK or FDK installation. Browser and Android builds do not run the package.

## Build and use

Run the Makefile from the repository root. The Linux builds place the command and the selected helpers in `target/vendor-codecs/bin`. Put that directory on `PATH` or set `SHRIMPLY_CODEC_DIR` to its absolute path. Run `shrimply codecs --help` or `ebi codecs --help` for the same commands as `shrimply-codecs --help`.

| Codec | Build | Example |
| --- | --- | --- |
| Shrimply AAC | `make -C vendor/codecs aac` | `shrimply codecs shrimply-aac stereo.f32 clip.aac 48000 192000` |
| FDK AAC | Install the FDK AAC development package, then run `make -C vendor/codecs fdk` | `ebi codecs fdk-aac stereo.wav clip.m4a 192000` |
| Blackmagic RAW | Set `BRAW_SDK` to the Linux directory of the extracted SDK, then run `make -C vendor/codecs braw` | `shrimply codecs braw take.braw take.mkv` |

The FDK tool builds from the pinned FFmpeg submodule with its GPL and nonfree options disabled. `shrimply-ffmpeg-fdk` can also be run directly with standard FFmpeg arguments for decoding, profile selection, or alternate containers. The Shrimply AAC library remains available in the standard exporter under GPLv3 or later. The package also builds it as a standalone AAC-LC encoder. The FDK command produces a separate audio file for import.

For BRAW, set `BRAW_RUNTIME_DIR` to an installed runtime matching the SDK used for the build, or place the runtime in the `BlackmagicRawAPI` directory beside the executable. The command uses `ffmpeg` and `ffprobe` from `PATH`. The `FFMPEG` and `FFPROBE` variables can specify other executables. The MKV contains 16-bit lossless RGB from the SDK’s rendered output and the original audio streams. RAW development settings cannot be edited in the converted file. Supply the original `.braw` file to retain the ability to render it again with different settings. Output publication requires a filesystem with hard-link support and preserves existing files.

## Licenses and distribution

The command launcher and BRAW adapter are [MIT licensed](LICENSE) and provided as is. The [Shrimply AAC encoder](shrimply-aac) is licensed under [GPLv3 or later](../../LICENSE). The FFmpeg helper and the vendor runtimes keep their respective license terms.

Blackmagic’s Developer License Agreement allows redistribution of designated API libraries in object form under §1.1(d). To stage a separate Linux package, run `make -C vendor/codecs package-braw` with `BRAW_SDK`, `BRAW_REDISTRIBUTABLES` pointing to the SDK-designated redistributable Linux libraries, and `BRAW_LICENSE` pointing to the terms supplied with that SDK. Keep the vendor license with the bundle. [Blackmagic Developer License Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2)

The FDK copyright license permits redistribution under its notice and source-availability conditions. Patent rights require separate coverage. For a release containing FDK, supply the exact notices and corresponding sources and verify the patent rights for the distribution. The build target produces a local executable. [FDK AAC license](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE) · [Pinned FFmpeg license](../../external/ffmpeg/LICENSE.md)
