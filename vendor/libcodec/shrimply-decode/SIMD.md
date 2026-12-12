# SIMD, GPU chroma reconstruction and seeking

Local Linux measurements on the i5-11400 and RTX 3060 Ti, 12 December 2026. The input is the same re-encoded 30 fps coastal footage as the original comparison. One IDR starts the clip and every subsequent picture is a P-frame. The harness targets the constrained profile described in the README. Timings end with decoded YUV in CPU memory for FFmpeg or GPU memory for WGPU. They exclude readback and display.

## Full 750-frame clip

Mode 11 compares original → optimized packing within one process. Both native legs overlap the upload thread with six decoding participants. In Chromium, the optimized leg can submit two batches before waiting. The original leg waits after each batch. Both legs share the shader module and FFmpeg parser. Each comparison measures two full passes with the order reversed, six matched random seeks and one forced seek through all 750 frames. No checkpoints were used.

| Runtime | Size | Playback fps | Change | Median random seek (ms) | Final frame (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 1080p | 548.4 → 574.5 | +4.8% | 645.9 → 596.2 | 1378.3 → 1313.9 |
| Chromium | 1080p | 234.7 → 272.1 | +16.0% | 1726.9 → 1274.6 | 2881.3 → 2508.1 |
| Vulkan | 2160p | 178.1 → 217.0 | +21.8% | 2124.7 → 1613.6 | 3738.9 → 3454.3 |
| Chromium | 2160p | 92.1 → 90.2 | -2.0% | 3612.5 → 3057.5 | 9353.0 → 7540.4 |

All 3,000 candidate frames matched FFmpeg byte for byte. The control frames, final playback outputs and seek targets matched by digest. Average upload stayed at 1.27 MB per 1080p frame and fell from 3.74 to 3.43 MB at 4K. Both browser 4K passes exceeded 60 fps. The optimized run varied from 70.2 to 110.1 fps, while the control varied from 86.3 to 97.8. Concurrent builds changed the CPU load. The small full-clip regression is included above.

## Four-pass 4K browser follow-up

To check the variability, this run used the first 180 frames of the same stream, four passes and 12 randomized seeks. The optimized passes ranged from 94.3 to 118.3 fps, while the controls varied from 44.7 to 100.4 fps. The shorter input and fluctuating build load limit direct comparisons with the 750-frame run.

| Runtime | Size | Playback fps | Change | Median random seek (ms) | Final frame (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Chromium | 2160p | 94.2 → 109.8 | +16.6% | 1210.0 → 863.5 | 1786.1 → 1551.9 |

## Direct software comparison on 180 frames

Each row shows six-thread FFmpeg → optimized hybrid on the same preloaded packets, with two alternating passes and six random seeks. Native uses mode 6 and the browser uses mode 5.

| Runtime | Size | Playback fps | Change | Median random seek (ms) | Final frame (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 1080p | 425.0 → 588.6 | +38.5% | 202.8 → 150.1 | 440.9 → 305.2 |
| Chromium | 1080p | 166.4 → 297.5 | +78.8% | 540.4 → 286.8 | 1080.6 → 586.3 |
| Vulkan | 2160p | 118.8 → 202.7 | +70.6% | 674.9 → 401.9 | 1454.5 → 833.8 |
| Chromium | 2160p | 46.1 → 117.4 | +154.5% | 1883.5 → 726.2 | 3806.0 → 1486.4 |

Native FFmpeg with automatic threading measured 404.5 and 515.8 fps at 1080p and 112.3 and 156.2 fps at 4K, before and after each native run. The CLI wall clock also includes parsing and the output pipeline. The earlier full-clip tests included automatic-threading results that exceeded the hybrid. These short runs cannot establish a universal speedup.

## Scrubbing with the two live GPU surfaces

Mode 7 compares checkpoint-only replay → Rust selection of the best resident surface or checkpoint. Both legs start after a full pass. The same 12 requests cover short forward runs, repeats and one-frame reversals near the middle checkpoint. The control primes FFmpeg at the IDR on each request. The candidate keeps the same GOP initialized and updates the single reference number when resuming. Totals exclude verification and presentation.

| Runtime | Size | Pictures decoded | Total time (ms) | Speedup | Checkpoints (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 1080p | 74 → 10 | 233.6 → 25.9 | 9.0× | 32.9 |
| Chromium | 1080p | 74 → 10 | 889.7 → 55.1 | 16.1× | 32.9 |
| Vulkan | 2160p | 74 → 10 | 768.6 → 74.3 | 10.3× | 59.3 |
| Chromium | 2160p | 74 → 10 | 1100.2 → 127.0 | 8.7× | 59.3 |

This is a warm, localized gesture on a 180-frame clip. The timing measures parser reuse and GPU reference reuse together. The two live surfaces are already part of decoding and consume no additional checkpoint memory. Concurrent compilation affected absolute times in the scrubbing tests, so the counts of frames decoded are more portable than the ratios. Random jumps outside the cached neighborhood still require replay.

## Individual changes

Each step uses a fresh paired experiment on 180 frames. A new run can have a different control rate. The vector instructions were verified in the binaries with objdump and llvm-objdump.

Mode 8 compares scalar scanning → simultaneous testing of 16 luma counts using SSE2 or WASM SIMD128.

| Runtime | Size | Playback fps | Change | Median random seek (ms) | Final frame (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 1080p | 444.1 → 480.0 | +8.1% | 202.1 → 185.7 | 407.7 → 387.1 |
| Chromium | 1080p | 282.8 → 287.6 | +1.7% | 318.5 → 309.8 | 672.0 → 621.4 |
| Vulkan | 2160p | 158.7 → 167.9 | +5.8% | 552.9 → 504.7 | 1110.9 → 1075.0 |
| Chromium | 2160p | 100.7 → 105.6 | +4.9% | 841.1 → 826.2 | 1783.0 → 1705.1 |

Mode 9 compares CPU → GPU chroma DC dequantization and inverse transform, with SIMD enabled in both.

| Runtime | Size | Playback fps | Change | Median random seek (ms) | Final frame (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 1080p | 474.0 → 471.9 | -0.4% | 182.5 → 176.7 | 375.1 → 380.1 |
| Chromium | 1080p | 300.2 → 290.5 | -3.2% | 297.5 → 304.7 | 607.5 → 596.2 |
| Vulkan | 2160p | 165.6 → 170.3 | +2.8% | 517.2 → 502.3 | 1078.4 → 1065.8 |
| Chromium | 2160p | 99.3 → 106.5 | +7.2% | 830.3 → 840.2 | 1762.3 → 1704.8 |

Mode 10 compares contiguous packing → direct uploads of the occupied slice ranges. Both legs use SIMD and GPU chroma DC.

| Runtime | Size | Playback fps | Change | Median random seek (ms) | Final frame (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 1080p | 499.1 → 480.6 | -3.7% | 176.6 → 172.2 | 370.8 → 1000.3 |
| Chromium | 1080p | 288.0 → 282.9 | -1.8% | 294.3 → 300.4 | 702.7 → 601.1 |
| Vulkan | 2160p | 170.7 → 179.4 | +5.1% | 546.3 → 481.6 | 1055.1 → 1010.4 |
| Chromium | 2160p | 105.6 → 111.4 | +5.6% | 804.2 → 752.9 | 1669.2 → 1608.8 |

The 1080p default keeps SIMD and contiguous uploads. The 4K default adds GPU chroma DC and direct slice uploads. The original input and decoder restrictions, build commands and modes are in the README.

A separate 200-frame, four-GOP test matched all 256 cached random targets at one and six threads across native and browser builds. Small CAVLC fixtures also passed modes 7 through 11 at both thread counts. The tests do not cover arbitrary H.264, reordered pictures or multiple reference frames.

See the [build and reproduction instructions](README.md) and the [earlier results](RESULTS.md) for context.
