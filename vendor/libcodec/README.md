# libcodec

The codecs in this directory are available under the [GNU Lesser General Public License, version 3 or later](COPYING.LESSER), together with the [GNU GPL terms it incorporates](../../LICENSE). The application links these codec libraries directly.

## Shrimply AAC

Shrimply AAC is an AAC-LC encoder used by the Shrimply exporter. A standalone build produces `target/libcodec/release/shrimply-aac`.

```sh
make -C vendor/libcodec
target/libcodec/release/shrimply-aac stereo.f32 clip.aac 48000 192000
```

The command takes stereo little-endian 32-bit float PCM, a sample rate in Hz, and a bitrate in bits per second. It writes ADTS AAC-LC.

## Shrimply Audio

`shrimply-audio` provides pure-Rust container indexing and sample-accurate random-seek audio decoders for PCM (WAV/RF64, AIFF/AIFC), FLAC (native & OggFLAC), ALAC (MP4/M4A/MOV), MP3 (MPEG-1/2/2.5 Layer III with ID3/Xing/Info/VBRI), AAC-LC (MP4/M4A/MOV & ADTS), Vorbis (Ogg), and Opus (CELT, SILK, and Hybrid in Ogg). `shrimply-audio-engine` uses it directly with automatic FFmpeg fallback for unsupported formats.

```sh
make -C vendor/libcodec/shrimply-audio test
make -C vendor/libcodec/shrimply-audio bench
```

## Video codec sessions

Ika calls `shrimply-video-codec` directly for native FFmpeg decoder and encoder sessions. Ika manages timing, hardware surfaces, and export settings. The browser worker builds the FFmpeg WebAssembly bridge from the same package for demuxing and software fallback.

## WebGPU ProRes

`shrimply-prores` takes demuxed progressive ProRes packets and reconstructs 10-bit or 12-bit 4:2:2 or 4:4:4 color and optional alpha on a WebGPU compute queue. It returns an RGBA texture with the original alpha association on the compositor's device. The Ebi browser player uses its FFmpeg decoder for interlaced clips and when a frame exceeds the WebGPU device limits.

The entropy tables and scan order reference SMPTE RDD 36 and FFmpeg's ProRes decoder. See the notices in the shader.

## WebGPU Blackmagic RAW

`shrimply-braw` decodes Blackmagic RAW (`.braw`) containers and packets with WebGPU compute passes for tile Huffman entropy decoding, dequantization, inverse DCT, edge deblocking, luma-guided chroma upsampling, 12-bit linearization, highlight recovery, white balance, color transforms, tone curves, and optional `.cube` 1D/3D LUTs. It outputs WebGPU RGBA8 textures for browser compositing as well as tightly packed `RGBA8` and 16-bit `RGB48LE` frames for native playback and export.
