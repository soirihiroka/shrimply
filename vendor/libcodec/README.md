# libcodec

Shrimply AAC is a GPLv3-or-later AAC-LC encoder. The Shrimply exporter uses its library. A standalone build needs only the Rust toolchain and this package. It produces `target/libcodec/release/shrimply-aac`.

```sh
make -C vendor/libcodec
target/libcodec/release/shrimply-aac stereo.f32 clip.aac 48000 192000
```

The command takes stereo little-endian 32-bit float PCM, a sample rate in Hz, and a bitrate in bits per second. It writes ADTS AAC-LC. The library and executable are covered by the [repository's GPL license](../../LICENSE).
