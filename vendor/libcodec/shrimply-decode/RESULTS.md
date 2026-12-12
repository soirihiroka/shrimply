# Original H.264 results

These measurements predate explicit vectorized packing, GPU chroma DC and live reference reuse. See the [updated measurements](SIMD.md) for the current defaults.

Measured on 2026-12-12 with an Intel Core i5-11400 (6 cores, 12 hardware threads) and RTX 3060 Ti on Linux. Native used Vulkan. Chromium 158.0.8127.107 reported NVIDIA Ampere via WebGPU. The software paths used the same repository FFmpeg 9.1 sources (74e4393) as the hybrid front end. The browser build used Emscripten SIMD and pthreads. System FFmpeg 8.1.4 with libx264 generated the fixtures. See the [benchmark instructions](README.md) for source, constraints and commands.

## Paired comparison

Both paths use the same six-thread slice pool and preloaded compressed packets. Each cell shows FFmpeg → compact hybrid. Playback is the median of two full passes, reversing decoder order in the second pass. The frame count column gives the longest seek distance including the IDR. The last column is a separate measurement at exactly that distance.

| Runtime | Size | Frames | Playback fps | Speedup | Median seek (s) | Random seeks won | Forced seek (s) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 1080p | 750 | 377.6 → 392.6 | 1.04× | 0.927 → 1.100 | 2/6 | 2.056 → 1.996 |
| Chromium | 1080p | 750 | 162.5 → 260.6 | 1.60× | 2.278 → 1.326 | 6/6 | 4.671 → 2.875 |
| Vulkan | 1080p | 250 | 324.0 → 372.9 | 1.15× | 0.338 → 0.318 | 8/12 | 0.689 → 0.788 |
| Chromium | 1080p | 250 | 97.3 → 164.9 | 1.69× | 0.731 → 0.552 | 11/12 | 1.975 → 1.732 |
| Vulkan | 2160p | 750 | 129.4 → 159.5 | 1.23× | 2.766 → 2.178 | 6/6 | 5.766 → 4.546 |
| Chromium | 2160p | 750 | 44.7 → 96.9 | 2.17× | 7.859 → 3.550 | 6/6 | 16.579 → 7.382 |
| Vulkan | 2160p | 250 | 126.4 → 157.3 | 1.24× | 0.838 → 0.656 | 12/12 | 1.985 → 1.547 |
| Chromium | 2160p | 250 | 47.5 → 101.0 | 2.12× | 2.316 → 1.252 | 12/12 | 5.353 → 2.446 |

FFprobe found two I-frames at frames 0 and 250 for the 500-frame sample (8.33 seconds per GOP), and just the opening I-frame for all 750 frames of the 25-second sample. All other pictures were P-frames. The longer encode used a keyframe limit of 1,000. There were only 750 frames to decode. Encoded bitrates were 11.9–12.0 Mbps at 1080p and 27.6–28.1 Mbps at 4K. The camera moves over breaking waves, and x264 reported only 16% skipped macroblocks in 1080p P-frames and 26% in 4K.

All 5,000 validation frames matched software YUV byte for byte across the two runtimes. All 72 random and eight forced seek pairs returned matching frame digests. In Chromium every compact pass averaged over 60 fps, with a low of 93.0 fps at 4K. The hybrid won 35 of 36 browser random seeks. Native compact won all 18 at 4K but lost four of six at 1080p with a single keyframe.

On the same 4K single-IDR stream, the browser hybrid needed 135 ms for the first 11 frames and 7.38 s for all 750. FFmpeg took 260 ms and 16.58 s respectively. The browser hybrid uploaded 3.74 MB per frame on average, about 362 MB/s at the measured throughput. For interactive editing, use shorter GOP proxies or cache intermediate references.

## Overlapping native uploads

Mode 6 adds one upload thread to the six decoding participants. The table uses a new measurement of FFmpeg in each run. These are separate runs from the compact table above. The upload thread consumes the same reconstruction data as mode 4. Byte comparison checks the two-buffer decode path synchronously, and the timed concurrent path checks the final playback and each seek target by digest.

| Runtime | Size | Frames | Playback fps | Speedup | Median seek (s) | Random seeks won | Forced seek (s) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 1080p | 750 | 235.1 → 361.0 | 1.54× | 1.241 → 0.940 | 5/6 | 2.441 → 2.799 |
| Vulkan | 1080p | 250 | 375.1 → 506.4 | 1.35× | 0.286 → 0.197 | 11/12 | 0.977 → 0.522 |
| Vulkan | 2160p | 750 | 73.0 → 73.7 | 1.01× | 9.512 → 7.903 | 3/6 | 7.272 → 12.027 |
| Vulkan | 2160p | 250 | 112.7 → 151.2 | 1.34× | 0.909 → 0.557 | 12/12 | 3.192 → 2.029 |

## Earlier upload-only trial

In this earlier version, the slice pool finished packing the payload before handing it to the uploader. In the final implementation above the uploader handles both tasks. Background builds varied between trials, so differences between versions include changes in host load.

| Runtime | Size | Frames | Playback fps | Speedup | Median seek (s) | Random seeks won | Forced seek (s) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 1080p | 750 | 414.6 → 484.4 | 1.17× | 0.865 → 0.691 | 6/6 | 1.801 → 1.498 |
| Vulkan | 1080p | 250 | 381.5 → 489.3 | 1.28× | 0.261 → 0.214 | 11/12 | 0.616 → 0.503 |
| Vulkan | 2160p | 750 | 126.0 → 183.0 | 1.45× | 2.931 → 1.921 | 6/6 | 5.723 → 4.038 |
| Vulkan | 2160p | 250 | 115.8 → 167.2 | 1.44× | 0.950 → 0.591 | 12/12 | 2.515 → 1.401 |

## Native FFmpeg automatic threading

The separate FFmpeg CLI used `-hwaccel none -threads 0` with null output. These fps measurements include elementary-stream parsing and the CLI pipeline. They allow automatic frame threading and use the FFmpeg benchmark wall clock. The first sample was taken after the initial experiments. The next two bracket the final pipeline run. The paired results above isolate reconstruction more closely.

| Size | Frames | First | Before | After | Median of three | Final hybrid median |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1080p | 750 | 385.8 | 531.5 | 383.2 | 385.8 | 361.0 |
| 1080p | 250 | 535.3 | 411.9 | 380.5 | 411.9 | 506.4 |
| 2160p | 750 | 180.9 | 127.9 | 34.9 | 127.9 | 73.7 |
| 2160p | 250 | 166.9 | 110.9 | 149.7 | 149.7 | 151.2 |

## Repeating both single-keyframe runs

On the first 1080p test with deferred packing the paired CPU rate fell from 294.1 to 176.2 fps between passes, while the hybrid changed from 289.3 to 432.6 fps. At 4K a concurrent build drove the CPU rate from 126.8 to 19.2 fps. Treat both initial 750-frame results as observations under contention. We repeated both cases once. The automatic CLI controls measured 568.6 fps before and 504.0 fps after the 1080p repeat, and 154.6 and 102.4 fps at 4K. The original data are retained above.

| Runtime | Size | Frames | Playback fps | Speedup | Median seek (s) | Random seeks won | Forced seek (s) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 1080p | 750 | 407.9 → 511.9 | 1.25× | 0.940 → 0.665 | 5/6 | 1.823 → 1.463 |
| Vulkan | 2160p | 750 | 117.7 → 164.3 | 1.40× | 4.407 → 2.164 | 6/6 | 6.279 → 4.230 |

These data do not establish a universal win over software FFmpeg. The machine was shared with unrelated builds. Small sample counts, CPU clock changes, GPU load and the different output locations all affect the comparison. The GPU result is ready to render. An application needing CPU pixels would also pay for readback.

## Earlier shader comparison

The initial 60-frame testsrc2 pattern used 12-frame GOPs and three passes. Values give median playback fps at one → six decoding threads. The host was busy and the early benchmark still counted software workers during timing. Treat these as exploratory results. The later compact variant and long-GOP timings are measured separately above.

| Runtime | Size | FFmpeg | Split | Fused | Sparse |
| --- | --- | ---: | ---: | ---: | ---: |
| Vulkan | 1080p | 214.9 → 263.6 | 276.7 → 387.7 | 239.0 → 363.8 | 245.9 → 352.8 |
| Chromium | 1080p | 120.4 → 294.5 | 185.9 → 300.5 | 163.1 → 309.3 | 197.1 → 234.1 |
| Vulkan | 2160p | 66.2 → 125.5 | 80.5 → 121.2 | 79.0 → 126.9 | 82.7 → 76.6 |
| Chromium | 2160p | 29.6 → 40.1 | 54.0 → 71.5 | 53.5 → 80.7 | 50.7 → 70.9 |

A separate 320×180 CAVLC smoke test matched software decoding in all four GPU variants in both runtimes. At this size dispatch and synchronization costs often exceeded the savings.

## Sparse GPU references

Mode 7 built a fresh GPU checkpoint index during one timed playback of the 750-frame clip. Playback fps includes creating and copying checkpoints. Every random target was measured twice with the same decoder, alternating order. Each arrow shows cold replay from the IDR → use of the index. These are warm-cache results after a full pass, separate from the comparison with FFmpeg. The compressed stream was resident for both. The six random targets were frames 10, 525, 210, 464, 336 and 382. Frame 10 misses the index at both sizes.

| Runtime | Size | References | Payload (MiB) | Playback fps | Median seek (ms) | Seek to frame 749 (ms) | Frames decoded for 749 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 1080p | 23 | 68.7 | 282.2 | 970.5 → 52.2 | 2205.7 → 36.3 | 750 → 14 |
| Chromium | 1080p | 23 | 68.7 | 182.9 | 1818.0 → 111.5 | 3175.8 → 68.8 | 750 → 14 |
| Vulkan | 2160p | 9 | 106.8 | 136.2 | 2397.1 → 363.2 | 5849.4 → 220.1 | 750 → 30 |
| Chromium | 2160p | 9 | 106.8 | 98.1 | 3666.0 → 549.2 | 7590.2 → 317.8 | 750 → 30 |

The 128 MiB cap applies only to checkpoint pixels. The working pair of references, compressed input, scratch space and driver allocations are extra. The stride was 32 frames at 1080p and 80 at 4K. At 4K this held nine of 750 pictures, 1.2% of the 8.69 GiB needed for all frames. The decoder checked the digests of all anchors and their immediate successors, including the first predicted picture after each restart. The frame counts include the IDR used to prime the parser.

## Reproduction details

Use the [build and run instructions](README.md). The measured Annex B files had the following SHA-256 digests.

```text
cfc18b63f91bbbbe067bf2e9b2505f3a363e44164d15e8f1a478ced7395deb8b  coast-1080-250.264
aa7395faa6d83d16d1a9fe318493a8de140e5702a6c0d122817b6ba0768d7217  coast-1080-1000.264
41c977ec8a4f8b79f25fcab91ab4d1b15426afc47e27ba1d02f0eb7f882f5988  coast-2160-250.264
91b8c3e2432e6f8db7ddfc3952472a1333c086160df4a4b9a28cf83d0d0ef1f0  coast-2160-1000.264
```
