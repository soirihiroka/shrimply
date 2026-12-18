---
name: editor-qa
description: Verify a packaged Shrimply editor end to end before Tumbleweed promotion, after release, or when investigating playback, export, GPU acceleration or silent NVDEC fallback.
---

# Shrimply editor QA

Exercise the packaged build on the target hardware. Record the channel, full commit from `shrimply version`, package digest or Flatpak commit, display session, GPU and driver. Check the channel and commit against the artifact under review. Keep the user's installation, projects and preferences intact. On Linux use a temporary `FLATPAK_USER_DIR` with an installed system runtime and a separate profile. Run every command through that same package.

## Create and reopen a project

1. Work in a fresh directory. Start with `shrimply cli search "create project"` and inspect matched commands with `--help` or `shrimply schema`. Preview edits with `--dry-run`. Use the binary editing API throughout.
2. Use two distinct moving clips, a timed editable title with fades and a stereo track with recognizable cues. Trim both clips, cut between them, and fade the ending. For the NVDEC check use two supported H.264 8-bit 4:2:0 sources covering the full timeline. A 10-second 30 fps project with a cut at frame 150 gives 300 frames. Record the expected frame ranges and audio cues before rendering.
3. Save, close, reopen in the desktop editor and compare tracks, trims, title, transitions and duration. Seek to the start, play through the cut, scrub backward, and inspect the actual preview. Capture the editor's logs from launch. `SHRIMPLY_NORI_INSPECT=1` enables the packaged editor's stdin controls, snapshots and screenshots.
4. Compare `shrimply player performance --project "$project"` before and after playback. Record the changes in clock skips and superseded frames, plus the rolling render p95. Confirm the start and end frames. Use a native display for playback conclusions. The toolbar shows the reciprocal of the last render time. Headless throughput, timeline progression and presented cadence are separate measurements.

## Verify export and acceleration

Use a fresh output path. Exercise the Export dialog for UI changes and record which export path completed. For the 300-frame example, capture the following evidence in a fresh QA directory using the candidate binary.

```sh
shrimply player benchmark --project "$project" --frames 300 > passes.json 2> preview.log
shrimply render --project "$project" --codec h264 -o output.mp4 > export.log 2>&1
ffprobe -v error -count_frames -show_streams -show_format -of json output.mp4
ffmpeg -v error -xerror -i output.mp4 -map 0:v:0 -map 0:a:0 -f null -
```

- Inspect frames inside and outside the title, both sides of the cut and the final fade. Check expected frame count, size, frame rate, timestamp continuity, duration, audio channels, audible content and sync against the source. Compare wall time with `output.mp4.benchmark.json` for renderer time, backend and encoder.
- On a supported NVIDIA system run `scripts/verify-nvdec.py` from this skill with the benchmark JSON, benchmark log, editor log and export log as arguments. Capture separate logs for this project only. The checker requires CUDA hardware frames in each path and rejects software fallback on the controlled sources. NVENC proves encoding only. GPU presence, FFmpeg capabilities and Vulkan rendering alone cannot prove NVDEC.
- On AMD and Intel verify VAAPI on Linux or D3D11 on Windows. Check for VideoToolbox on macOS. Export with the matching VAAPI, AMF, Quick Sync or VideoToolbox encoder and confirm the active hardware engine on the device. Check the selected encoder against the output report. Test unsupported hardware and hybrid GPUs separately.
- On Android play and export on a physical device. Match the app process and timestamps to the actual decoder and encoder component names in logcat or media diagnostics. Check for a vendor hardware codec. MediaCodec can choose software and byte-buffer mode does not produce hardware surfaces.
- For decoder changes also exercise supported 10-bit footage and a separate software-only input. Check color and fallback output independently. Keep intentional fallback cases out of the NVDEC evidence.
- Report failures, skipped checks and missing hardware explicitly. Withhold a passing NVDEC verdict without runtime evidence. Compare fixes on the same project, device and display. Include the project and export paths, measured results, and any remaining release blockers.
