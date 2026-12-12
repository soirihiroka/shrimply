# H.264, HEVC, VP8, VP9 and AV1 compute decoding experiments

This standalone workspace benchmarks software decoding and hybrid Rust/wgpu decoding on Linux Vulkan and Chromium WebGPU. All modes avoid fixed-function video decoding. Two opt-in AV1 modes use software WebCodecs. The editor continues using its existing decoder.

| Package | Responsibility |
| --- | --- |
| `shrimply-decode-core` | Compressed packet storage, keyframe indexing, Annex B and IVF splitting, GPU program descriptions |
| `shrimply-decode-h264` | AVC NAL classification, packing strategies, reconstruction hook and motion/residual kernels |
| `shrimply-decode-hevc` | HEVC NAL classification, sample adaptive offset (SAO) records and shader |
| `shrimply-decode-vpx` | VP8 and VP9 IVF indexing, per-codec edge parameters and a shared deblocking shader |
| `shrimply-decode-av1` | AV1 OBU indexing, WASM SIMD prediction and filtering, grain metadata, GPU film-grain synthesis and the dav1d build |
| `shrimply-decode` | FFmpeg session and platform bridge, GPU resources, playback, seeking and validation. The CLI and browser invoke the same benchmark in `src/bench.rs`. |

The codec crates depend only on the core. The runner links them together. Its Makefile builds against the FFmpeg checkout under `external/ffmpeg`. The hooks run in build-only copies of three FFmpeg source files. The generator checks the insertion points and stops if they change. The previous H.264 directory links here and output stays in `target/h264` for compatibility.

## AV1

For the [4K60 browser experiment](4K60.md), use `--codec av1 --runtime wasm --modes 13`. Chromium software handles reconstruction and Rust schedules WebGPU film grain and delivery. Mode 12 leaves grain in Chromium and measures upload alone. Each mode pairs against Chromium software decoding the original stream to CPU frames. Both include a separate paced test with per-frame GPU completion times. Chromium manages its own threads, shown as zero in the CSV. The FFmpeg validator uses six threads.

### Portable AV1 modes

Use `--codec av1` for the paired run or add `--modes 7` for resident frames and forward seeking. The AV1 fixtures use libaom realtime encoding, profile 0, 8-bit 4:2:0, one visible picture per IVF packet, no hidden frames and repeated sequence headers at keyframes. The parser expects sized OBUs. The source is re-encoded with libaom’s first film grain test vector. The control flag `--no-grain` disables that vector.

FFmpeg’s libdav1d decoder performs entropy decoding, prediction, reconstruction and all in-loop filters on the CPU. Both legs use dav1d's automatic frame parallelism at the same thread count. At six threads this permits three frame contexts. Pass `--av1-delay 1` for the previous low-latency setting or `--av1-delay 2` through `6` to tune the limit. Higher throughput can cost extra buffering before the first output. The runner submits packets until a picture is ready, then drains the bounded range once at its end.

On WASM the hybrid adds SIMD128 kernels for eight-tap subpixel motion compensation, including compound predictors, and the luma constrained directional enhancement filter (CDEF). Small widths, scaled predictions and chroma CDEF retain the stock implementation. Pass `--av1-stock` to measure GPU grain with the original CPU kernels. The FFmpeg leg always uses the original dav1d kernels. Native uses dav1d's assembly and copies decoded planes into a Vulkan staging view directly. See [AV1 measurements](AV1.md).

The application of film grain is fixed at decoder creation, so paired mode keeps two separate sessions. In the hybrid leg FFmpeg exports film grain parameters and generates small grain and scaling tables. WGSL reads the block offsets, blends overlapping regions when enabled, scales and clips the grain and writes the output. Grain lives only in the displayed picture, so no GPU feedback is needed. Frames without grain upload directly. The CSV `grain` row records how many validation frames dispatched the shader. The decoder name `av1_grain` includes the direct upload path when this count is zero.

Cold AV1 seeks stop submitting packets at the target. Live seeks may queue a few following pictures for forward playback. The seek count in the CSV includes those new packets and excludes any already queued. Random AV1 seeks skip grain synthesis on intermediate frames. The software leg uses the default decoder output including grain on every frame. Their timings measure different amounts of grain work. As with VPx, an exact hit can select an existing surface, and forward playback can keep the live decoder state.

The Makefile uses the same dav1d dependency already enabled in `packaging/linux-ffmpeg.py`. The first build downloads the pinned 1.5.5 source archive from VideoLAN, checks its SHA-256 and builds 8-bit static libraries with Meson and Ninja. Set `DAV1D` to a local extracted 1.5.5 source directory to build offline. The private FFmpeg adapter uses the same libdav1d and AV1 parser sources for both targets.

## HEVC and VPx

Use **only trusted benchmark fixtures**. All three implementations require progressive 8-bit YUV 4:2:0 with one visible picture per packet. The HEVC encoder emits single-slice closed GOPs with repeated headers, no B pictures, 32-pixel CTBs, WPP and SAO. VP8 and VP9 use IVF without invisible alternate references. VP9 uses profile 0. The code reads private FFmpeg state and can abort on other streams. It is an experiment for these encoders.

FFmpeg handles entropy decoding, prediction, transforms and residual reconstruction. For HEVC it also performs deblocking. The GPU executes band and edge SAO on an immutable copy of the deblocked picture. For VP8 and VP9 the GPU applies the loop filter using the codec’s edge strengths. Each diagonal of macroblocks or superblocks waits for the left, top and top-right dependencies. Individual rows run in parallel, then a barrier separates the column pass. Chroma shares the luma scheduling order.

- Mode 0 runs FFmpeg software decoding. Mode 4 runs the GPU filter. Mode 5 compares both with alternating order and identical random targets. Mode 5 is the default for HEVC, VP8, VP9 and AV1.
- During continuous GPU filtering the decoder returns the result to FFmpeg’s reference picture before decoding a dependent frame. The timed path includes transfers and waits. Chromium transfers a mapped view straight into Emscripten memory. Native uses the mapped buffer directly. Random seeks decode intermediate dependencies on the CPU and run the GPU filter on the requested picture.
- Mode 7 keeps the CPU reference chain during playback, uploads sparse outputs directly into a 128 MiB GPU cache and runs the GPU filter at the end. Exact hits select a resident surface. A live decoder can advance within the same GOP. Other misses restart at the keyframe. A saved output alone cannot restore probability tables or a list of reference pictures. The scrub trace compares exact hits alone with live cursor reuse on the same targets.
- The software baseline uses the same build, FFmpeg decoder and slice thread setting. The CSV worker field for the new codecs reports the configured thread count. Available parallelism depends on partitions, tile columns and CTB rows. In particular VP8 has four coefficient partitions and VP9 uses at most four tile columns here. The browser pool provides up to twelve workers for the two validation sessions.

VP8 uses a conservative row handoff in both legs. In the local FFmpeg copy, the first worker waits for the previous group's bottom row to finish filtering. The original slice schedule produced intermittent pixel differences even between two software decoders on the 720-frame input. This adjustment affects software timings too. No upstream files are changed.

Run from this directory after following the build instructions below. Replace the input with a local clip. See [measured results](MULTI.md) for the exact fixtures and limitations.

```sh
out=../../../target/h264
for c in hevc vp8 vp9 av1; do
    python3 bench.py --codec "$c" --source "$out/7574335.mp4" --gop 1000 --frames 120 --sizes 1080 2160 --threads 6 --rounds 2 --seeks 3 --output "$out/pair-$c.csv"
    python3 bench.py --codec "$c" --fixture "$out/browser-run/pair-$c-1080.$c" --sizes 1080 --threads 6 --modes 7 --rounds 1 --seeks 3 --output "$out/cache-$c.csv"
done
python3 summary.py "$out"/pair-*.csv "$out"/cache-*.csv
```

## H.264

See the [SIMD and GPU measurements](SIMD.md) for the current build and the [earlier benchmark](RESULTS.md) for the original playback, random seek and full-GOP tests.

Rust indexes Annex B access units, controls seeking, schedules GPU work and checks output. The C adapter links the repository's FFmpeg with a hook at macroblock reconstruction. FFmpeg handles CABAC/CAVLC, partition and motion-vector parsing, intra reconstruction and the initial dequantization. The optimized 4K path sends chroma DC coefficients to the shader for inverse transform and scaling. For inter blocks the hook **bypasses** FFmpeg reconstruction. WGSL reads the last GPU reference, performs quarter-pixel luma and eighth-pixel chroma motion compensation, inverse 4×4 transforms, residual addition and clipping. Two packed YUV420 buffers alternate as reference and destination.

| Mode | Implementation |
| --- | --- |
| 0 | FFmpeg software decoding |
| 1 | Separate prediction and residual passes |
| 2 | Fused reconstruction, one invocation per 4×4 block |
| 3 | Copy the reference on GPU and dispatch only changed macroblocks |
| 4 | Compact the sparse record table, short-circuit zero-motion skips and pack IDR rows on slice workers. Reuse upload buffers on Vulkan. |
| 5 | Run modes 0 and 4 back to back on the same stream and thread pool, reversing order on alternate rounds |
| 6 | Native paired variant of mode 4. Two reusable CPU buffers let a separate upload thread compact payloads and submit GPU work while the slice pool parses the next frame. The timer includes thread startup and teardown. |
| 7 | Compact decoder with a sparse GPU checkpoint index. Measures both warm seeks and replay from the IDR on the same targets. |
| 8 | Compare the original 24-block scalar scan to SIMD luma masks with CPU chroma DC. |
| 9 | Compare SIMD alone to SIMD with the chroma DC transform on the GPU. |
| 10 | Compare contiguous and disjoint uploads with SIMD and GPU chroma DC enabled in both. |
| 11 | Compare the original packing with the optimized configuration. Both native legs use the upload thread. Only the optimized browser leg overlaps batches. |

Modes 4–7 and the optimized leg of mode 11 use SSE2 or WASM SIMD128 to reorder and test the 16 inter-luma block counts together. The packer visits only set bits in the resulting mask. Other native architectures use a scalar mask. At 2160p the shader also reads three words per coded chroma DC plane, reconstructing four DC values without four separate zero-filled blocks. The slice workers leave their payloads in place. A small list of byte ranges after the active record table directs uploads to the original offsets in the GPU buffer. At 1080p the packer keeps CPU chroma DC and one contiguous upload.

The WASM adapter uses Emscripten pthreads and SIMD. It passes a view of its shared memory directly to WebGPU. The local server sets the isolation headers required by shared memory. The benchmark rejects software GPU adapters. H.264 validation counts unique slice workers and reports their peak per frame. Other codecs report the configured thread count.

## Supported H.264 input

Use only trusted fixtures generated by this benchmark. It is a research harness coupled to FFmpeg internals. It assumes progressive 8-bit 4:2:0, one previous reference, ordered row-aligned slices, constrained intra prediction, no B-frames, no weighted prediction, no sub-8×8 motion, no 8×8 transform and no deblocking. The GPU reference omits the CPU surface for inter blocks, so neighboring intra blocks must not depend on them. Unsupported input may abort the process. Ordinary phone and camera H.264 streams often need features outside this subset.

## Build and run

Run here with the repository Rust toolchain, wasm32-unknown-unknown, NASM, Emscripten, the wasm-bindgen CLI matching the root lockfile, Python 3, Meson, Ninja, FFmpeg with the encoders used for fixture generation (libx264, libx265, libvpx or libaom) and Chromium with a working Vulkan adapter. Override BINDGEN and CHROME for non-default executable paths. The benchmark creates a disposable Chromium profile and serves only its build directory on loopback.

```sh
make -j6
make check
out=../../../target/h264
python3 bench.py --threads 1 6 --output "$out/pattern.csv"
python3 summary.py "$out/pattern.csv"
```

Use `--runtime native` or `--runtime wasm` to select one target. `--cavlc` replaces CABAC. The default synthetic source is testsrc2. `--source` transcodes footage to the constrained test profile. `--annex-b` reuses a generated stream without transcoding, with one matching `--sizes` value.

### Long GOPs

The real-world input was [Polina's 3840×2160 coastal drone footage](https://www.pexels.com/video/sea-waves-crashing-through-a-rocky-shore-7574335/) at 30 fps. The camera recording is re-encoded to isolate keyframe spacing. The original High profile stream is not supported directly.

```sh
curl -fL https://videos.pexels.com/video-files/7574335/7574335-uhd_3840_2160_30fps.mp4 -o "$out/coast.mp4"
python3 bench.py --source "$out/coast.mp4" --frames 500 --gop 250 --threads 6 --modes 5 --rounds 2 --seeks 6 --output "$out/shore.csv"
python3 bench.py --source "$out/coast.mp4" --frames 750 --gop 1000 --threads 6 --modes 5 --rounds 2 --seeks 3 --output "$out/extreme.csv"
python3 summary.py "$out/shore.csv" "$out/extreme.csv"
```

Repeat those two commands with `--runtime native --modes 6` in place of `--modes 5` and distinct output names for the native upload pipeline. To test the automatic thread selection of the native FFmpeg CLI, use the same encoded file. The following command emits the real elapsed time in seconds. Divide the frame count by that value for fps.

```sh
ffmpeg -hide_banner -nostats -benchmark -hwaccel none -c:v h264 -threads 0 -i "$out/browser-run/extreme-2160.264" -an -fps_mode passthrough -f null -
```

For the full optimization comparison, use the previously generated single-keyframe fixtures.

```sh
for h in 1080 2160; do
    python3 bench.py --annex-b "$out/browser-run/extreme-$h.264" --sizes "$h" --threads 6 --modes 11 --rounds 2 --seeks 3 --output "$out/compare-$h.csv"
done
python3 summary.py "$out/compare-1080.csv" "$out/compare-2160.csv"
```

For the shorter comparisons use the first 180 access units of each fixture, preserving the opening headers. Use modes 8, 9 and 10 separately for the individual changes. Use mode 5 for browser FFmpeg and 6 for native FFmpeg.

```sh
for h in 1080 2160; do
    ffmpeg -v error -i "$out/browser-run/extreme-$h.264" -frames:v 180 -c:v copy -f h264 "$out/short-$h.264"
    for mode in 8 9 10; do
        python3 bench.py --annex-b "$out/short-$h.264" --sizes "$h" --threads 6 --modes "$mode" --rounds 2 --seeks 3 --output "$out/ab-$h-$mode.csv"
    done
    python3 bench.py --annex-b "$out/short-$h.264" --sizes "$h" --threads 6 --modes 7 --rounds 1 --seeks 6 --output "$out/live-$h.csv"
done
```

The additional four-pass test uses the 4K short stream, `--runtime wasm --modes 11 --threads 6 --rounds 4 --seeks 3`.

The source SHA-256 was `78db834145a651fe2dc4a9f0ab1be73a474851788138342b22908581ace23221`. Confirm the actual I-frame positions with FFprobe before comparing different encoders.

## H.264 sparse storage

Modes 3 and 4 copy the previous reference on the GPU, skip unchanged blocks and store a block mask plus payloads only for nonempty residuals or intra pixels. No motion or residual records survive the frame upload. The working set includes two YUV surfaces, scratch buffers sized for dense worst-case frames and transfer buffers. The benchmark also holds compressed packets and validation hashes.

Mode 7 adds an optional **128 MiB budget for checkpoint pixels**. Only selected YUV references stay on the GPU. The sorted index uses a binary search, rejects references from other GOPs and falls back to the IDR on a miss. It retains only the selected references and live surfaces. Playback timing includes creating and copying these references. Each pass starts with an empty index.

For these one-reference P-only x264 fixtures, picture order count type 2 and a four-bit frame number allow a checkpoint at a frame number wrap. The stride is the smallest multiple of 16 that fits the budget over the clip. The decoder checks the stream state at capture. Rust tracks the frame on each of the two existing GPU surfaces. It chooses the most recent usable picture at or before the target. A resident hit can select a surface directly. A stored checkpoint requires a GPU copy. Exact hits need no CPU decode. For subsequent P-pictures in the same GOP, a version-specific C adapter updates the short reference number and picture order counters. When switching GOPs the decoder first consumes the IDR to reload parameter sets. Only the restored GPU pixels participate in inter prediction. This shortcut depends on the tested profile and must not be used for general H.264.

Use a long GOP. The default 12-frame GOP has no eligible checkpoints. Run the following for each height with the previously generated extreme fixture.

```sh
for h in 1080 2160; do
    python3 bench.py --annex-b "$out/browser-run/extreme-$h.264" --sizes "$h" --threads 6 --modes 7 --rounds 1 --seeks 6 --output "$out/cache-$h.csv"
done
python3 summary.py "$out/cache-1080.csv" "$out/cache-2160.csv"
```

Mode 7 alternates cached and uncached seek order by sample. Both paths start from the same in-memory compressed input. The `cache` row gives checkpoint count, round, allocated pixel bytes and stride. The `cold_seek` and `cold_tail` rows bypass stored references. The regular `seek` and `tail` rows include restoration and any CPU parser priming. An uncached control invalidates live frame labels so its output cannot prime a repeated target. The first pass also replays the same short scrub sequence twice near the middle checkpoint. `checkpoint` resets to a checkpoint and primes the IDR for each request. `scrub` enables parser and live surface reuse. Both runs start without live labels. Times are summed across the gesture and exclude digest checks. The first pass checks each saved frame and its immediate successor against the software reference by digest.

## Timing and verification for H.264

- Input is preloaded. Indexing, device creation, shader compilation, verification and output readback are outside the stopwatch. Playback covers every access unit and includes a flush at the start. Uncached seeks flush and decode from the preceding IDR through the requested frame. Only mode 7 retains checkpoints across seeks.
- Both paths return decoded YUV at their natural destination, CPU RAM for FFmpeg and GPU memory for compute. Timings include command preparation, uploads and waiting for GPU completion. Native and control runs drain every eight frames. Optimized WebGPU uses two batches of up to eight frames each and waits for the final fence before stopping the timer. They exclude color conversion, compositing, presentation, demuxing and I/O. FPS measures throughput, not display cadence.
- Before timing, read back and compare every output byte of the candidate against software decoding, including chroma and padded rows. GPU comparison controls are checked against those reference digests. Match the digest of each timed seek to the corresponding validated frame. The same seeded random targets are used across decoders. Paired modes share the validated thread pool and switch reconstruction at decoder resets.
- In the raw CSV, `verified` gives the frame count, measured peak workers, total upload bytes and sequence digest. For `play`, `seek` and `tail`, the last four fields are frames decoded, round, microseconds and zero-based target (unused for playback). The tail is the last frame at maximum distance from an IDR. It is excluded from random-seek quantiles. With fewer than 20 seeks the nearest-rank p95 is the maximum.
