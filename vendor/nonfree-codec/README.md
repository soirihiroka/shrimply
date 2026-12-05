# Nonfree codec package

The package runs as a separate process. Shrimply and native Ebi pass local file paths to `shrimply-codecs` and read the resulting media through their normal import paths. The main builds require no proprietary SDK or FDK installation. Browser and Android builds do not run the package.

## Build and use

Run the Makefile from the repository root. The Linux builds place the command and the selected helpers in `target/nonfree-codec/bin`. Put that directory on `PATH` or set `SHRIMPLY_CODEC_DIR` to its absolute path. Run `shrimply codecs --help` or `ebi codecs --help` for the same commands as `shrimply-codecs --help`.

| Codec | Build | Example |
| --- | --- | --- |
| FDK AAC | Install the FDK AAC development package, then run `make -C vendor/nonfree-codec fdk` | `ebi codecs fdk-aac-decode clip.m4a stereo.wav` |
| Blackmagic RAW | Set `BRAW_SDK` to the Linux directory of the extracted SDK, then run `make -C vendor/nonfree-codec braw` | `shrimply codecs braw take.braw take.mkv` |
| RED R3D | Run `make -C vendor/nonfree-codec` and install REDline from RED | `shrimply codecs red take.R3D take.mov` |

The FDK tool builds from the pinned FFmpeg submodule with its GPL and nonfree options disabled. To encode AAC-LC, use `ebi codecs fdk-aac stereo.wav clip.m4a 192000`. `shrimply-ffmpeg-fdk` also accepts standard FFmpeg arguments for profile selection and other supported audio containers. The `fdk-aac-decode` command produces a PCM WAV for import. The standard exporter links the free [Shrimply AAC encoder](../libcodec).

For BRAW, set `BRAW_RUNTIME_DIR` to an installed runtime matching the SDK used for the build, or place the runtime in the `BlackmagicRawAPI` directory beside the executable. The command uses `ffmpeg` and `ffprobe` from `PATH`. The `FFMPEG` and `FFPROBE` variables can specify other executables. The MKV contains 16-bit lossless RGB from the SDK’s rendered output and the original audio streams. RAW development settings cannot be edited in the converted file. Supply the original `.braw` file to retain the ability to render it again with different settings. Output publication requires a filesystem with hard-link support and preserves existing files.

The RED command uses REDline from `PATH` or the executable specified by `REDLINE`. It applies the shot’s color metadata and RMD color adjustments and produces a ProRes 4444 MOV. [REDline for Linux](https://www.reddigitalcinema.com/download/redline-linux-beta) · [REDCINE-X for macOS](https://www.reddigitalcinema.com/download/redcine-x-pro-mac) · [REDCINE-X for Windows](https://www.reddigitalcinema.com/download/redcine-x-pro-win)

## Licenses and distribution

The command launcher and BRAW adapter are [MIT licensed](LICENSE) and provided as is. The FFmpeg helper and the vendor tools keep their respective license terms.

Blackmagic’s Developer License Agreement allows redistribution of designated API libraries in object form under §1.1(d). To stage a separate Linux package, run `make -C vendor/nonfree-codec package-braw` with `BRAW_SDK`, `BRAW_REDISTRIBUTABLES` pointing to the SDK-designated redistributable Linux libraries, and `BRAW_LICENSE` pointing to the terms supplied with that SDK. Keep the vendor license with the bundle. [Blackmagic Developer License Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2)

The FDK copyright license permits redistribution under its notice and source-availability conditions. Patent rights require separate coverage. For a release containing FDK, supply the exact notices and corresponding sources and verify the patent rights for the distribution. The build target produces a local executable. [FDK AAC license](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE) · [Pinned FFmpeg license](../../external/ffmpeg/LICENSE.md)

Install REDline separately under RED’s software license. The SDK agreement’s runtime redistribution grant applies to designated SDK components in an SDK-based program. [RED software license](https://www.reddigitalcinema.com/legal/red-software-license-agreement) · [RED SDK agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement)
