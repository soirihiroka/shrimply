# AV1 frame parallelism, SIMD and upload costs

For the newer software WebCodecs and WebGPU comparison, see [4K60](4K60.md). The measurements below use dav1d compiled to WASM or native code.

Local Linux measurements on December 12, 2026 UTC. See the [implementation and constraints](README.md) and [first comparison](MULTI.md).

**The final 720-frame browser run reached 102.1 fps versus 71.6 fps for software, a 43% gain.** Both hybrid passes exceeded 60 fps. Median cold seek time fell 31%, though even the faster path still took 8.8 seconds to reach frame 719 from the start. Native 1080p performance was close at 364 versus 357 fps.

At 4K the browser improved from 18.5 to 27.9 fps over 120 frames. Both passes were below the source rate of 30 fps. Native 4K improved from 79.7 to 89.6 fps. These figures cover a grain-enabled stream. The clean 1080p browser control had a much smaller gain and native clean playback was faster in software.

## What changed

The earlier harness forced dav1d's one-frame low-delay setting on every workload. The decoder now queues compressed packets until a visible frame is ready and drains the remaining pictures at the end of a range. The default at six workers is three AV1 frame contexts, including on the FFmpeg control. This increases startup buffering. It permits decoding the next pictures while preparing the current output.

A V8 sample profile of the threaded 1080p WASM front end identified motion compensation as a major cost. Of 31,613 program-counter samples mapped to compiled WASM functions, the two eight-tap interpolation routines accounted for 31.5%, deblocking for 21.9% and CDEF block filtering for 10.7%. These samples exclude the browser GPU driver. They guided the choice of kernels and do not measure end-to-end frame time.

- The browser candidate processes eight columns at once for fractional motion compensation. It keeps compound predictions at intermediate precision and uses wider sums for two-axis interpolation. A SIMD128 kernel also applies the luma constrained directional enhancement filter. Narrow blocks, scaled motion compensation, chroma CDEF and deblocking keep the existing dav1d paths. The native decoder keeps its assembly routines.
- The native hybrid writes visible planes and grain metadata directly to a write-only wgpu staging view. This eliminates a full-frame intermediate copy. Tightly packed source planes in both runtimes use one bulk copy each.
- Frame reconstruction stays on the CPU. WGSL applies film grain to the output without changing the decoder's reference frames. The clean control skips the shader. All grain tests use libaom's first test vector over real footage.

## Paired playback

The two columns of rates are medians of two complete passes with order reversed on the second. The ratio divides hybrid throughput by matching FFmpeg software throughput. The 720-picture browser test was run twice. The first run preceded the final native staging and bulk plane copy changes. The old [one-frame browser repeat](MULTI.md) was 49.23 fps hybrid and 49.25 fps software. The within-run comparison is more informative because system load varies.

| Runtime | Input | FFmpeg fps | Hybrid fps | Ratio | Hybrid range |
| --- | --- | ---: | ---: | ---: | ---: |
| Chromium | 1080p × 720 | 71.62 | 102.1 | 1.43× | 96.93–107.27 |
| Vulkan | 1080p × 720 | 356.72 | 363.99 | 1.02× | 360.75–367.23 |
| Chromium | 1080p × 720 first run | 77.08 | 113.08 | 1.47× | 109.68–116.49 |
| Chromium | 4K × 120 | 18.5 | 27.86 | 1.51× | 27.05–28.66 |
| Vulkan | 4K × 120 | 79.65 | 89.63 | 1.13× | 84.3–94.96 |
| Chromium | 1080p × 48 | 71.65 | 98.43 | 1.37× | 93.52–103.33 |
| Vulkan | 1080p × 48 | 340.55 | 327.3 | 0.96× | 326.07–328.53 |
| Chromium | 4K × 24 | 17.57 | 26.86 | 1.53× | 25.59–28.13 |
| Vulkan | 4K × 24 | 82.66 | 90.74 | 1.10× | 84.29–97.19 |
| Chromium | 1080p × 48 clean | 104.43 | 112.45 | 1.08× | 106.87–118.03 |
| Vulkan | 1080p × 48 clean | 381.05 | 329.5 | 0.86× | 310.27–348.74 |

Both paths use the same FFmpeg libdav1d decoder, source bytes, configured worker count and frame delay. The CPU result is in RAM and the hybrid result is GPU-resident YUV. The hybrid timer includes uploads, dispatches and waiting for GPU completion. Both exclude file I/O, indexing, validation, converting to RGB and displaying frames. Throughput above 60 fps does not establish 60 Hz presentation or first-frame latency. The native results include small wins and losses. They do not establish a consistent advantage.

## Cold access and scrubbing

These are medians of four deterministic requests and a separate seek to the last frame, all in milliseconds. The 720-frame sample has one keyframe and requests frames 9, 504, 201 and 445. The tail seek to 719 requires decoding 720 pictures. The 120-frame 4K sample also has a single keyframe and requests 1, 84, 33 and 74. For cold seeks the queue ends exactly at the target. The hybrid skips applying grain to intermediate frames, while the default dav1d control applies it while decoding each picture.

| Runtime | Input | FFmpeg p50 | Hybrid p50 | FFmpeg tail | Hybrid tail |
| --- | --- | ---: | ---: | ---: | ---: |
| Chromium | 1080p × 720 | 4282.9 | 2954.8 | 9886.7 | 8798.3 |
| Vulkan | 1080p × 720 | 959.6 | 836.4 | 1984.2 | 1847.7 |
| Chromium | 1080p × 720 first run | 4782.6 | 2667.6 | 9940.2 | 5933.1 |
| Chromium | 4K × 120 | 3283.9 | 1932.5 | 6000.6 | 3776.4 |
| Vulkan | 4K × 120 | 650.1 | 594.0 | 1438.7 | 1289.2 |
| Chromium | 1080p × 48 | 303.6 | 198.9 | 688.5 | 437.3 |
| Vulkan | 1080p × 48 | 74.1 | 66.8 | 155.3 | 130.1 |
| Chromium | 4K × 24 | 626.9 | 473.8 | 1317.8 | 799.1 |
| Vulkan | 4K × 24 | 140.3 | 142.8 | 291.9 | 256.9 |
| Chromium | 1080p × 48 clean | 234.2 | 220.5 | 499.0 | 436.7 |
| Vulkan | 1080p × 48 clean | 71.2 | 65.2 | 125.2 | 141.2 |

On the same 12-request [editing trace](MULTI.md), the exact-output cache alone required 267 submissions. Live cursor reuse required 38, including three queued for future requests. Native time fell from 768.5 to 99.5 ms and browser time from 2,426.4 to 288.5 ms. Both runs started with the same 11 cached pictures (34,467,840 bytes). These are cache-policy comparisons, separate from the FFmpeg controls.

## Isolating the costs

### Frame delay

Six-thread, 48-frame 1080p sweep before adding the custom SIMD kernels or native direct staging. Two passes per configuration. The browser benefited most from the automatic setting in this sweep. The test is too short and noisy to establish a universal optimum.

| Frame contexts | WASM FFmpeg fps | WebGPU fps | Native FFmpeg fps | Vulkan fps |
| --- | ---: | ---: | ---: | ---: |
| 1 | 46.9 | 51.43 | 227.6 | 185.04 |
| 2 | 62.35 | 79.6 | 287.39 | 283.46 |
| Auto (3) | 74.93 | 99.11 | 310.77 | 276.49 |
| 4 | 72.34 | 95.33 | 281.52 | 300.18 |
| 6 | 63.34 | 77.62 | 299.22 | 308.97 |

### SIMD

For the CPU-only control, Node ran the same Emscripten module in one process with one decoding thread, the same exported film grain records and no GPU work. The stock and custom kernels alternated first position over four measured passes after warm-up. Median process CPU time changed from 37.39 to 32.47 ms per frame (13.2% less CPU time). SHA-256 over all 48 reconstructed pictures and their grain records matched across both paths.

A separate Chromium comparison of the SIMD switch ran under fluctuating load. The six-thread FFmpeg control alone varied between 15.47 and 63.59 fps across those sessions. The raw stock-yes and stock-no CSVs are included for transparency. They cannot reliably attribute a speedup to SIMD alone.

### Native staging

Four trials with alternating release binaries on the same short clips. The first binary uses the original packing step with frame parallelism enabled. The second writes directly to wgpu staging and also uses the bulk plane copy. These numbers cover both changes.

| Resolution | Packed fps | Direct fps | Ratio |
| --- | ---: | ---: | ---: |
| 1080p | 329.99 | 330.47 | 1.00× |
| 2160p | 80.18 | 91.30 | 1.14× |

## Verification and reproduction

The harness compared every byte of YUV, including chroma and padded rows, to the stock FFmpeg path before timing. It checked the final frame and each seek against the resulting hashes. The repeated inputs matched their earlier digests. This tests constrained progressive 8-bit 4:2:0 AV1 with one visible frame per packet. It provides no evidence for arbitrary AV1 streams, high bit depths, hidden pictures or other grain parameter sets.

Hardware and versions match [the original run](MULTI.md). Use the local coastal source, generated fixtures and the [build steps](README.md). Run from this directory after building. The archive `target/h264/av1-results.zip` contains the raw and summarized CSVs, input SHA-256 sums, profile counts and the CPU timing script. Extract it under `target/h264/av1-study` to use the script beside `browser-run`.

```sh
out=../../../target/h264
for n in 48 720; do
    python3 bench.py --codec av1 --sizes 1080 --fixture "$out/browser-run/coast-$n-1080.av1" --threads 6 --rounds 2 --seeks 2 --modes 5 --output "$out/repeat-$n.csv"
done
python3 bench.py --codec av1 --sizes 2160 --source "$out/7574335.mp4" --frames 120 --gop 1000 --threads 6 --rounds 2 --seeks 2 --modes 5 --output "$out/repeat-4k.csv"
python3 bench.py --codec av1 --sizes 1080 --fixture "$out/browser-run/coast-48-1080.av1" --threads 6 --rounds 1 --seeks 3 --modes 7 --output "$out/repeat-cache.csv"
python3 summary.py "$out"/repeat-{48,720,4k,cache}.csv
node "$out/av1-study/kernels.mjs"
```

For a clean control substitute `clean-48-1080.av1`. For the original scheduling and stock WASM kernels, add `--av1-delay 1 --av1-stock`. Use a distinct output for each control. Mode 5 pairs with software automatically.
