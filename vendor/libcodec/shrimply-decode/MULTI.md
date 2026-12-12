# HEVC, VP8, VP9 and AV1 local results

December 12, 2026 UTC. For the subsequent frame-parallel AV1 implementation and updated results, see [AV1](AV1.md). See [README](README.md) for the implementation and input restrictions, [RESULTS](RESULTS.md) and [SIMD](SIMD.md) for the earlier H.264 runs.

**Keep the software path for sequential playback by default.** HEVC SAO and VP8/VP9 deblocking feed reference pictures. Every dependent frame needs a GPU round trip in this design. AV1 film grain only touches the displayed output, making it a better candidate for GPU work. Even so, a consistent advantage over software and sustained 60 fps in the browser remain unproven. For interactive edits the strongest improvement came from avoiding redundant decode work.

## Playback and random access

Each cell gives **FFmpeg software / hybrid**. Higher fps and lower milliseconds are better. The browser compares multithreaded WASM FFmpeg with WASM plus WebGPU. AV1 uses the same FFmpeg libdav1d adapter on both sides. The clean control just uploads the decoded picture. Its validation reported zero grain dispatches.

| Codec | Size | Native fps | Native seek p50 ms | Browser fps | Browser seek p50 ms |
| --- | --- | ---: | ---: | ---: | ---: |
| HEVC | 1080p | 144.40 / 117.92 | 118.87 / 125.31 | 72.29 / 57.87 | 341.92 / 447.42 |
| HEVC | 2160p | 69.70 / 43.15 | 203.62 / 215.74 | 31.25 / 14.35 | 367.00 / 484.08 |
| VP8 | 1080p | 186.01 / 83.00 | 184.06 / 161.79 | 114.03 / 38.24 | 220.72 / 272.24 |
| VP8 | 2160p | 42.66 / 30.59 | 271.14 / 318.45 | 19.94 / 16.40 | 445.38 / 571.90 |
| VP9 | 1080p | 192.82 / 101.43 | 169.68 / 127.73 | 58.18 / 43.48 | 409.21 / 401.34 |
| VP9 | 2160p | 39.40 / 26.26 | 341.27 / 310.73 | 15.14 / 12.61 | 854.44 / 839.10 |
| AV1 | 1080p | 211.50 / 146.01 | 102.57 / 96.15 | 52.48 / 53.57 | 448.27 / 381.31 |
| AV1 | 2160p | 65.71 / 58.65 | 194.47 / 176.14 | 14.94 / 17.62 | 931.93 / 697.15 |
| AV1 clean | 1080p | 271.70 / 224.06 | 95.92 / 84.73 | 65.54 / 60.85 | 421.63 / 353.93 |

These are medians from two passes of 48 frames at 1080p or 24 frames at 2160p. The order reverses on pass two. The six zero-based targets were 0, 33, 13, 29, 21, 24 at 1080p and 0, 16, 6, 14, 10, 12 at 2160p. Each random request starts from the preceding keyframe. The extra last-frame probe is excluded from the median. The short runs are sensitive to scheduling, browser warm-up and background load. Treat small differences as inconclusive.

## Extreme keyframe spacing

One keyframe followed by 719 inter pictures at 1080p, 24 seconds of footage. One timed pass per row, software first. The two random targets were frames 9 and 504. The tail request for frame 719 required decoding all 720 frames. The two browser rows show run-to-run variation on the same AV1 file. Work on the VP8 build and tests overlapped the first run. I ran the repeat without competing codec jobs. Other applications remained active.

| Codec | Runtime | fps | Random p50 ms | Tail ms |
| --- | --- | ---: | ---: | ---: |
| HEVC | native | 196.54 / 66.88 | 1743.25 / 2470.26 | 7533.30 / 10129.12 |
| VP8 | native | 87.58 / 54.42 | 3534.22 / 2911.66 | 8353.83 / 8437.41 |
| VP9 | native | 184.69 / 75.58 | 1458.91 / 2565.63 | 3834.57 / 5103.39 |
| AV1 | native | 279.00 / 190.19 | 955.88 / 905.56 | 2619.22 / 2314.62 |
| AV1 | wasm | 56.71 / 42.01 | 4493.01 / 7216.58 | 12844.84 / 12868.35 |
| AV1 | wasm repeat | 49.25 / 49.23 | 4901.45 / 7065.19 | 14063.63 / 11981.55 |

The browser verified all 720 AV1 frames used grain in both runs. The hybrid seek applies grain only to the requested output. Software dav1d applies it to each intermediate picture. This comparison measures the whole seek strategy, so it cannot isolate the cost of the shader. HEVC and VPx use software for the intermediate pictures of a seek and GPU filtering on the target. Only AV1 had the long browser run in this series. The 4K measurements above cover short prefixes only.

## Interactive scrub

Mode 7 uses the same 48-frame 1080p inputs. It saves every fourth non-key output, 11 padded YUV pictures or 34,467,840 bytes here, under a 128 MiB pixel budget. The budget excludes live surfaces, decoder state and working buffers. HEVC and VPx keep the software reference chain and upload selected pictures during the cache build. AV1 can run the shader throughout because grain never enters the references.

Each time pair shows **exact cached outputs only / same outputs plus live state reuse**. Both runs begin with the same sparse index and no live cursor. Total times cover 12 requests for frames 25, 26, 27, 26, 27, 27, 28, 32, 33, 32, 33, 34. Keeping two recent surfaces and advancing a live decoder where possible reduced the work from **267 to 35 decoded pictures** on every codec and runtime. Timings exclude the initial cache build, which is measured by the separate cached playback row in each CSV.

| Codec | Native ms | Speedup | Browser ms | Speedup |
| --- | ---: | ---: | ---: | ---: |
| HEVC | 1795.3 / 196.7 | 9.1× | 8283.6 / 943.7 | 8.8× |
| VP8 | 2808.2 / 393.7 | 7.1× | 10051.8 / 416.3 | 24.1× |
| VP9 | 2828.8 / 224.5 | 12.6× | 4957.6 / 718.7 | 6.9× |
| AV1 | 1200.7 / 169.4 | 7.1× | 7018.6 / 689.3 | 10.2× |

This speedup is relative to the exact-hit cache. It measures one editing gesture and provides no guarantee on a cold random jump. Saving output pixels alone cannot recreate the decoder's full reference lists and entropy state.

## Method and scope

- Intel Core i5-11400, GeForce RTX 3060 Ti, NVIDIA 620.85.02, Vulkan or Chromium 158.0.8127.107 WebGPU, wgpu 31, local FFmpeg revision `74e4393`, dav1d 1.5.5, Emscripten 7.0.5 with SIMD128 and pthreads. Six decoder threads requested per session. Partition counts, tiles and wavefront dependencies constrain actual concurrency. AV1 uses a one-frame delay and separate sessions since grain application is configured at open. No hardware video decoder.
- The benchmark compares decoded YUV in CPU memory against output resident on the GPU. The timer includes uploads, dispatch, completion and reference feedback where required. It excludes I/O, parsing the input into packets, validation, color conversion and display. Throughput alone does not establish smooth frame pacing.
- Untimed validation checks every output byte including chroma and padded rows against software. The runner checks the last frame of timed playback and every timed seek against the validated digests. The same fixture produced the same validation signature across runtimes wherever both ran. Some short AV1 CSVs predate the grain counter. The long and cached runs record the count explicitly.
- VP8 originally showed intermittent single-byte mismatches in software-only testing. Both VP8 legs use a build-local row completion barrier in the FFmpeg copy. Three successive six-thread 720-frame software checks passed after that change. The VP8 software results therefore include the cost of the barrier. Other codecs do not use it.
- The source is [Polina's coastal drone footage](https://www.pexels.com/video/sea-waves-crashing-through-a-rocky-shore-7574335/), 3840×2160 at 30 fps. Controlled re-encodes use 8-bit 4:2:0, one visible picture per packet and a requested GOP of 1000. Short HEVC and VPx inputs use the first 48 or 24 packets of 120 or 60 frame encodes, updating the IVF count where applicable. AV1 uses direct 48 or 24 frame encodes with libaom's first synthetic grain vector except for the clean control. The fixture restrictions exclude many production streams.
- This is a standalone experiment. The codec crates supply packet classification and the GPU stages. FFmpeg still performs entropy decoding and substantial CPU reconstruction, including dav1d's in-loop AV1 processing. The editor is unchanged.

## Reproduction

Build from this directory as in the [README](README.md). The local raw results archive at `target/h264/multi-results.zip` contains CSVs, their summary and the fixture SHA-256 manifest. Inputs remain under `target/h264/browser-run`. For example, run the following commands from this directory.

```sh
out=../../../target/h264
(cd "$out/browser-run" && sha256sum -c ../multi-results/SHA256SUMS)
for c in hevc vp8 vp9 av1; do
    python3 bench.py --codec "$c" --sizes 1080 --fixture "$out/browser-run/coast-48-1080.$c" --threads 6 --modes 5 --rounds 2 --seeks 3 --output "$out/replay-1080-$c.csv"
    python3 bench.py --codec "$c" --sizes 2160 --fixture "$out/browser-run/coast-24-2160.$c" --threads 6 --modes 5 --rounds 2 --seeks 3 --output "$out/replay-2160-$c.csv"
    python3 bench.py --codec "$c" --sizes 1080 --fixture "$out/browser-run/coast-48-1080.$c" --threads 6 --modes 7 --rounds 1 --seeks 2 --output "$out/replay-cache-$c.csv"
    python3 bench.py --codec "$c" --sizes 1080 --fixture "$out/browser-run/coast-720-1080.$c" --threads 6 --modes 5 --rounds 1 --seeks 2 --runtime native --output "$out/replay-long-$c.csv"
done
python3 bench.py --codec av1 --sizes 1080 --fixture "$out/browser-run/coast-720-1080.av1" --threads 6 --modes 5 --rounds 1 --seeks 2 --runtime wasm --output "$out/replay-browser-av1.csv"
python3 bench.py --codec av1 --sizes 1080 --fixture "$out/browser-run/clean-48-1080.av1" --threads 6 --modes 5 --rounds 2 --seeks 3 --output "$out/replay-clean-av1.csv"
python3 summary.py "$out"/replay-*.csv
```
