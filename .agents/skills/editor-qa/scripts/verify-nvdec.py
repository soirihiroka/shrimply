#!/usr/bin/env python3
"""Check packaged Shrimply logs from a project containing only NVDEC-capable video."""

import argparse
import json
import re
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("benchmark", type=Path)
parser.add_argument("preview_log", type=Path)
parser.add_argument("editor_log", type=Path)
parser.add_argument("export_log", type=Path)
parser.add_argument("export_benchmark", type=Path)
args = parser.parse_args()

errors = []
export = json.loads(args.export_benchmark.read_text())
if export["encoder"] != "h264_nvenc" or not export["frame_count"]:
    errors.append("Missing H.264 NVENC output")
else:
    print(f"NVENC encoded {export['frame_count']} frames")
passes = json.loads(args.benchmark.read_text())["result"]["passes"]
for name in ("Cold", "Warm", "Scrub"):
    run = next((p for p in passes if p["pass"] == name), None)
    if not run or not run["frames"] or run["cleared_frames"]:
        errors.append(f"{name} preview pass missing, empty or contains cleared frames")
        continue
    if name != "Scrub" and run["frames"] != export["frame_count"]:
        errors.append(f"{name} preview and export frame counts differ")
    counters = run["profile"]["counters"]
    hardware = counters.get("Video decode / Hardware frames for preview", 0)
    software = counters.get("Video decode / Software frames for preview", 0)
    print(f"{name} preview decoded {hardware} hardware and {software} software frames")
    if not hardware or software:
        errors.append(f"{name} preview did not use hardware decoding exclusively")

for log in (args.preview_log, args.editor_log, args.export_log):
    contents = re.sub(r"\x1b\[[0-9;]*m", "", log.read_text(errors="replace"))
    directions = ["CUDA to Vulkan"]
    if log == args.export_log:
        directions.append("Vulkan to CUDA")
        if export.get("backend") != "vulkan" or not re.search(
            r'video_export\{.*backend="vulkan".*video export started', contents
        ):
            errors.append("Expected Vulkan in both the export log and benchmark")
    for direction in directions:
        if f'Shared video transfer direction="{direction}"' not in contents:
            errors.append(f"{log} lacks a shared {direction} transfer")
    if re.search(
        r"using host transfer|cu->cu.*failed|CUDA_ERROR_|cannot allocate memory|\bOOM\b|"
        r"out[ _-]?of[ _-]?(?:(?:device|host|gpu)[ _-]?)?memory",
        contents,
        re.I,
    ):
        errors.append(f"{log} contains a host fallback, CUDA error or out-of-memory error")
    frames = [
        line.split()
        for line in contents.splitlines()
        if "received first decoded video frame" in line
    ]
    if not frames:
        errors.append(f"{log} lacks decoder evidence")
    elif any(
        "frame_format=CUDA" not in f
        or not {"hardware_surface=true", "hardware_decoded=true"}.intersection(f)
        for f in frames
    ):
        errors.append(f"{log} contains a non-NVDEC decoder session")
    else:
        print(f"{log} confirmed {len(frames)} CUDA decoder sessions")

if errors:
    raise SystemExit("\n".join(errors))
