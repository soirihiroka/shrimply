# macOS Packaging

## App icon

Edit `Shrimply.icon` (Tumbleweed) or `dev/Shrimply.icon` (Dev) in Apple's Icon Composer and run `make macos-icon` to compile `Assets.car` and `Shrimply.icns` into `target/macos-icon/`. Do not set `applicationIconImage` at runtime, as it overrides the asset catalog icon.

## FFmpeg

`make macos-ffmpeg` builds FFmpeg under `target/macos-ffmpeg` with Homebrew `libvorbis` and `libvpx`, patched to require hardware VideoToolbox decoding.
