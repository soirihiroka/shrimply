---
name: editor-qa
description: Use only when the user explicitly requests the editor-qa skill for Shrimply playback, capture, export or release checks.
---

# Shrimply editor QA

Exercise the packaged build on the target hardware. Record the channel, full commit from `shrimply version`, package digest or Flatpak commit, display session, GPU and driver. Check the channel and commit against the artifact under review. Keep the user's installation, projects and preferences intact. On Linux use a temporary `FLATPAK_USER_DIR` with an installed system runtime and a separate profile. Run every command through that same package. Check the effective profile directories inside the sandbox before opening projects or granting trust. A separate Flatpak installation alone still shares app settings. Use `flatpak run --command=env` to set the profile variables inside the sandbox.

Keep automated UI sessions off the user's desktop. Use a private display without physical input, Nori's stdin commands and stdout responses, and screenshots for visual checks. On Linux an existing headless compositor (for example `gamescope --backend headless --expose-wayland`) can preserve hardware acceleration. Unset inherited displays before starting it, expose only the private socket to the app, verify socket identity inside Flatpak and confirm the GPU, backend and actual frame size. Stop if isolation fails. Never focus a user's window or inject global keys. Use a dedicated physical session only with consent. Report virtual compositor timings separately from physical presentation.

Keep playback, seeking, and monitoring off physical speakers. Route QA to a private muted virtual output, verify the app's actual audio connections, and analyze exported audio offline. Also try a video-only timeline with no audio device. Keep other sessions and system audio settings unchanged.

When QA uncovers a reproducible defect, trace and fix it, then repeat the failing check on a package built from the fix. Keep the workload, device and measurements comparable. Record before and after evidence, any remaining failures and the reason for any blocked fix. Verify the export backend in both logs and benchmark JSON against the actual graphics adapter separately from the video codec.

## Create and reopen a project

1. Work in a fresh directory. Start with `shrimply cli search "create project"` and inspect matched commands with `--help` or `shrimply schema`. Preview edits with `--dry-run`. Use the binary editing API throughout.
2. Use two distinct moving clips, a timed editable title with fades and a stereo track with recognizable cues. Trim both clips, cut between them, and fade the ending. For the NVDEC check use two supported H.264 8-bit 4:2:0 sources covering the full timeline. A 10-second 30 fps project with a cut at frame 150 gives 300 frames. Record the expected frame ranges and audio cues before rendering.
3. Save, close, reopen in the desktop editor and compare tracks, trims, title, transitions and duration. Seek to the start, play through the cut, scrub backward, and inspect the actual preview. Capture the editor's logs from launch. `SHRIMPLY_NORI_INSPECT=1` enables the packaged editor's stdin controls, snapshots and screenshots.
4. Compare `shrimply player performance --project "$project"` before and after playback. Record the changes in clock skips and superseded frames, plus the rolling render p95. Confirm the start and end frames. Use a dedicated native display for physical playback conclusions. The toolbar shows the reciprocal of the last render time. Headless throughput, timeline progression and presented cadence are separate measurements.

## Verify export and acceleration

Test hardware acceleration first on the controlled and mixed projects. Verify the GPU adapter, hardware decoding of supported sources in editor playback and export, and the hardware encoder independently. Match runtime logs and output metadata to the candidate and project. Check for software fallback even when the command succeeds. Mark missing evidence or unavailable hardware as unverified.

If GPU memory runs out, **notify the user immediately**, before retrying or changing paths. Report the workload, failing stage, error and available GPU memory if measurable. Leave other applications running. Retry the same project and settings on the GPU when memory is available, then verify the hardware path, full frame count and output again. Preserve both attempts. Only run a CPU export if the user requests it. A CPU result cannot satisfy the hardware check.

Use a fresh output path. Exercise the Export dialog for UI changes and record which export path completed. For the 300-frame NVIDIA example, capture the following evidence in a fresh QA directory using the candidate binary.

```sh
shrimply player benchmark --project "$project" --frames 300 > passes.json 2> preview.log
shrimply render --project "$project" --codec h264-nvenc -o output.mp4 > export.log 2>&1
ffprobe -v error -count_frames -show_streams -show_format -of json output.mp4
ffmpeg -v error -xerror -i output.mp4 -map 0:v:0 -map 0:a:0 -f null -
```

- Inspect frames inside and outside the title, both sides of the cut and the final fade. Check expected frame count, size, frame rate, timestamp continuity, duration, audio channels, audible content and sync against the source. Compare wall time with `output.mp4.benchmark.json` for renderer time, backend and encoder.
- On a supported NVIDIA system run `scripts/verify-nvdec.py` from this skill with `passes.json preview.log editor.log export.log output.mp4.benchmark.json` as arguments. Benchmark the entire timeline and capture separate logs for this project only. The checker requires matching preview and export frame counts, Vulkan in both the export log and benchmark, hardware frames and shared CUDA to Vulkan transfers in each path, Vulkan to CUDA on export, and an H.264 NVENC output report. It rejects CUDA driver errors, software decoding and logged host fallback on the controlled sources. NVENC proves encoding only. GPU presence, FFmpeg capabilities and Vulkan rendering alone cannot prove NVDEC.
- On AMD and Intel verify VAAPI on Linux or D3D11 on Windows. Check for VideoToolbox on macOS. Export with the matching VAAPI, AMF, Quick Sync or VideoToolbox encoder and confirm the active hardware engine on the device. Check the selected encoder against the output report. Test unsupported hardware and hybrid GPUs separately.
- On Android play and export on a physical device. Match the app process and timestamps to the actual decoder and encoder component names in logcat or media diagnostics. Check for a vendor hardware codec and confirm hardware surface output (`hardware_surface=true`, `frame_format=MEDIACODEC`). Start a fresh app process per workload. Verify a nonzero decoder surface and the renderer’s first successful shared transfer from AHardwareBuffer to Vulkan (NV12 or YCbCr). Check changing source markers on screen and in the decoded export against their reference frames. A codec name or a capability probe alone cannot establish this. MediaCodec software fallback or byte-buffer mode (`Using surface 0x0`, `hardware_surface=false`) is a hardware-decode failure.
- For decoder changes also exercise supported 10-bit footage and a separate software-only input. Check color and fallback output independently. Keep intentional fallback cases out of the NVDEC evidence.
- Report failures, skipped checks and missing hardware explicitly. Withhold a passing NVDEC verdict without runtime evidence. Compare fixes on the same project, device and display. Include the project and export paths, measured results, and any remaining release blockers.

## Verify new features before release

Before promoting `dev` to `main`, enumerate every user-visible feature, media format, UI workflow, CLI subcommand, and platform addition introduced since `main` (from `git log origin/main..HEAD` and the draft release notes), and double-check each one on the packaged candidate build rather than relying only on the fixed playback/export checks.

1. Exercise every new feature end-to-end on each applicable target (desktop package, Android APK, Web/WASM editor, Ebi Studio, CLI, and project server). Verify save, reopen, live preview, and export where relevant.
2. Check both normal paths and edge/recovery paths (cancel, retry, invalid/missing inputs, trust prompts, and unsaved-change protection).
3. Verify visual layout, icons, scopes, and controls in screenshots or live inspection—not just exit codes.
4. Report a per-feature checklist with pass/fail verdicts, evidence, and any untested feature or platform explicitly called out as a gap.

## Stress the complete timeline before promotion

The short controlled project isolates decoder regressions. Release QA also requires a separate saved and reopened mixed project on a desktop package.

1. Record host RAM, available disk, GPU memory and the editor process tree. Link a real, seekable video whose on-disk logical length exceeds physical RAM. Use unique visible frame numbers or moving markers across the full file. Verify the actual byte and frame counts, duration and disk allocation. Sparse padding, repeated references and a large uncompressed estimate for a small compressed file do not qualify. Leave room for caches and output.
2. Overlap the large source with long-GOP hardware video, grouped Krita and Photoshop artwork, animated Ebi and a Manim scene, timed text and stereo audio. Change a layer or group in each layered source, check hidden children and confirm the saved result after reopening. Approve only the exact Manim file written for this run, in an isolated profile. Check visible animation at multiple times. Offline cards, still substitutions, missing layers, failed workers and unevaluated scenes are failures.
3. Use a recorded seed and at least 100 nonmonotonic seeks across the entire timeline. Include both ends, adjacent frames around cuts, jumps between distant GOPs and repeated returns after cache churn. Exercise rapid superseding seeks separately. Compare settled preview pixels and visible source markers against independent reference frames. A successful seek response alone proves only that the request was accepted.
4. Play through overlapping scenes and export the full timeline. Decode the entire result with errors fatal, compare reference frames, verify audio cues, timestamps, frame count and final source frame. Record cold and warm seek latency, p95 and worst latency, failures, process and GPU memory peaks, clock skips, GPU transfers, encoder and wall time. Watch for growing memory across repeated cycles, deadlocks, crashes and errors on close.
5. Record build IDs, assets, commands, seed, evidence and any skipped cases. Keep the controlled codec verdict separate. Do not report release QA as passed with missing mixed-project evidence.

## Check cached media and warm playback

1. Use a 60 fps timeline with actual 60 fps motion. Play it once, then repeat at least two warm passes with identical settings. Include local files, cuts between different files and split instances of one file, reverse scrubs, re-entry after leaving the clip and any downloaded project media. Sample the actual preview throughout each transition. Flag **any** “Loading media” flash for already cached media, including a single frame. Check for stale or blank frames too. Confirm a genuinely pending remote read and a missing file still give the right feedback.
2. Measure render time and actual presentation intervals separately. On Android sample SurfaceFlinger latency for the editor surface frequently enough to overlap its history. Deduplicate actual presentation timestamps, exclude zero and pending entries, and check gaps for missing samples. Record display refresh, source and timeline rates, resolution, window, sample count, skips, p50, p95 and worst interval. Compare visible frame markers against the expected sequence to catch repeated images.
3. Compare windowed and fullscreen playback of the same 1080p60 sequence, including playback across cuts, entering and exiting while playing, seeking and repeated toggles. Measure each mode cold and twice warm. Separate transition stalls, controls visible and controls hidden. Check native output size, frame pacing, duplicate frames, hardware paths, clock skips and render cost. Flag sustained regressions even if both modes meet budget.
4. On a physical Android device verify edge-to-edge video in both orientations. Wait for the transport to hide, then tap the video and verify the controls reappear and work. Status and navigation bars must hide, a swipe must reveal them temporarily without shifting playback, and Back and the exit button must each restore both bars, safe insets and touch targets. Repeat after backgrounding and resuming.
5. Flag any workload that repeatedly exceeds 1000/60 ms at warm p95. Report each failing device, scenario and pass, including lesser throughput for seek and export separately. Use 1000 divided by p95 milliseconds for the equivalent rate. Keep 24/30 fps source pacing, average throughput, UI redraws and the toolbar reading separate from 60 fps playback evidence. If presentation telemetry is unavailable, report the gap.

## macOS QA

Check `LOCAL.md` (if present) or user instructions for an available macOS target (local or over SSH, covering Intel x86_64 and/or Apple Silicon arm64 as available). Never copy private IPs, hostnames, or personal device details from `LOCAL.md` into tracked files, PRs, or public release notes.

1. Keep the host's installed app, preferences, and user projects intact. Mount or extract the packaged `.dmg` / `.app` into a temporary QA directory and run the bundled binary from there with isolated temporary `HOME` / `XDG_*` or QA project paths where supported; check `shrimply version` and the app bundle `Info.plist` (`CFBundleShortVersionString`, bundle ID, icon) against the candidate artifact and channel.
2. Keep audio muted or routed to a silent virtual output if available, and never play test audio on physical speakers. Do not activate the camera or microphone without explicit consent. Avoid disrupting an active user desktop session; on a dedicated/headless macOS QA host, confirm display resolution, refresh rate, and Metal GPU adapter before measuring UI or playback.
3. Verify Metal rendering and VideoToolbox hardware decoding and encoding on the controlled 300-frame project (`player benchmark`, `render --codec h264-videotoolbox` or the default VideoToolbox encoder, `ffprobe`, and fatal `ffmpeg -v error -xerror` decode). Confirm VideoToolbox hardware decode/encode in logs and `output.mp4.benchmark.json` rather than assuming GPU presence implies hardware video acceleration.
4. Exercise warm 1080p60 playback (windowed and fullscreen, checking for loading flashes, frame pacing, and clean exit/restore), all 3 UI themes (`adwaita`, `material-expressive`, `liquid-glass`), and all new features introduced since `main` (including CLI/Ebi tools bundled in the app). Measure against the device's performance tier in the table below (non-workstation Macs use the "Other devices" 70+ fps / ~14.29 ms target plus the 60 fps real-time gate).
5. Unmount temporary disk images, stop any QA processes, and remove temporary app copies, projects, caches, and exported outputs before finishing.

## Performance targets

| Device | Most UI interactions | Warm p95 playback, including demanding timelines |
| --- | --- | --- |
| Reference workstation | 500+ fps (2 ms) | 100+ fps (10 ms) |
| Other devices, including phones | 70+ fps (about 14.29 ms) | 70+ fps (about 14.29 ms) |

- Keep the 60 fps real-time checks above on every device. Report misses by device, theme, scenario and pass. Count passes meeting each target and report unverified cases separately.
- Use an isolated offscreen session with no refresh cap or a verified virtual refresh well above the target. Drive continuous input without sleeps between events. Measure completed interactions per second and p50/p95 frame times. Separate UI recording, GPU submission, completion, presentation waits and input queue delays. Report throughput and p95 separately. A 60 Hz display alone cannot verify 70+ fps capacity.
- Run `player benchmark` twice per project where available. Compare the Warm pass’s GPU-completed `p95_delivery_interval_ns` with 1,000,000,000 divided by the device’s playback target. Report `p95_ns` (request latency) separately. Check for cleared, stale or repeated frames. Include accelerated multi-clip playback, complex layered scenes and the oversized project. Keep random seeks, export and real-time display cadence separate.

## Measure UI performance in every theme

1. Enumerate the editor's available themes on each target. Run every UI performance check in **each** one, currently Adwaita, Material Expressive and Liquid Glass. Confirm the active theme in the UI or inspection snapshot. On desktop use `SHRIMPLY_NORI_THEME=adwaita`, `material-expressive` and `liquid-glass` with identical window size, display, scaling, project and preferences.
2. Pause on the same frame to isolate UI work. Repeat scrolling, scrubbing, panel resizing, sheet animation, menu and inspector interaction, and fullscreen transitions. Move the pointer or tap to keep the transport visible, let it hide, then reveal it again. Repeat while playing to expose contention. Include the native fullscreen resolution and check restored bounds.
3. Collect input latency, UI recording and frame times, and actual display intervals separately. Desktop `RUST_LOG=shrimply_nori::app=trace` exposes `Nori presented frame` CPU timings. Frame submissions and renderer metrics alone cannot establish display cadence. Report each theme, action and state separately, with a cold pass and at least two warm passes. Apply the same 60 fps p95 flag to each warm UI workload. Record missing evidence or any unavailable theme.

## Record real video

“Live media” means a reusable **Live Video** or **Live Microphone** clip. For video, use the video track’s **+ → Live Video**, select the clip and use **Inspector → Live Input** to select the camera and record a take. The track-header Record button is a separate feature. A disabled header button says nothing about live clip support. Importing a recording made in another program leaves this check untested.

Get explicit consent before adding a clip that could activate a device. Use a private, unshared project for a short local video-only take. Keep the microphone off unless separately authorized. Check live preview, stop, save, reopen, scrub across both ends and export. Verify moving decoded frames, timestamps, duration, boundaries and dropped frames in the original and output. Check camera release after stopping and closing. Keep the footage and screen captures private, remove test footage and caches after verification, and report unavailable inputs or permissions. On Android also check system Files for open, cancel, creation and export, then reopen the saved file from Files.

## Stream Android video to a PC

1. With explicit consent for camera capture and streaming, run a temporary project server bound to loopback. Connect the phone over USB with ADB reverse forwarding. Verify client and server versions, sign in, create a private shared project and confirm edits propagate both ways.
2. On the phone add **Live Video**, choose a local camera and verify it stays off until **Share Camera with Project** is enabled on that device. Keep the PC playhead inside the clip. Verify changing PC preview frames and advancing decoded packet sequences **before** the recording finishes. Check the phone's actual hardware encoder.
3. Record a short video-only take. Check camera release on stop and backgrounding. Confirm the server received the complete file, compare its digest, then reopen and render from the PC. Compare orientation, center, all four edges, and aspect ratio with the live preview, including a portrait source on a landscape timeline. Verify clip duration and distinct frames independently of the stream.
4. Revoke temporary grants, remove USB forwarding, stop the server and remove all test footage, caches and credentials. Report any step that could not be verified.
