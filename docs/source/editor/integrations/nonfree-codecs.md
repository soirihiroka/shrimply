# Nonfree Codecs

Desktop builds on Linux, macOS, and Windows can decode local RED R3D (`.r3d`)
and Blackmagic RAW (`.braw`) footage through an isolated worker process without
bundling proprietary vendor SDKs into the main editor binary.

## Setup by format

| Format | Availability | Setup |
| --- | --- | --- |
| RED R3D (`.r3d`) | Linux x86-64 Flatpak, Apple Silicon macOS app, Windows x86-64 build | Open **Settings → Integrations → Nonfree Codecs**, review the vendor license agreement, download the adapter and runtime libraries, and toggle decoding on for new clips. |
| Blackmagic RAW (`.braw`) and custom builds | Source build | Build the worker and vendor adapters against the vendor SDKs, then point `SHRIMPLY_BRAW_WORKER` or `SHRIMPLY_RED_WORKER` at the worker executable. See [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) for SDK versions and build flags. |

For vendor SDK and runtime license terms, see
[Licenses](../../licenses.md#nonfree-sdk-and-codec-terms).
