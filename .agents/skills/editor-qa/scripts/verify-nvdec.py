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
args = parser.parse_args()

errors = []
passes = json.loads(args.benchmark.read_text())["result"]["passes"]
for name in ("Cold", "Warm", "Scrub"):
    run = next((p for p in passes if p["pass"] == name), None)
    if not run or not run["frames"] or run["cleared_frames"]:
        errors.append(f"{name} preview pass missing, empty or contains cleared frames")
        continue
    counters = run["profile"]["counters"]
    hardware = counters.get("Video decode / Hardware frames for preview", 0)
    software = counters.get("Video decode / Software frames for preview", 0)
    print(f"{name} preview decoded {hardware} hardware and {software} software frames")
    if not hardware or software:
        errors.append(f"{name} preview did not use hardware decoding exclusively")

for log in (args.preview_log, args.editor_log, args.export_log):
    frames = [
        re.sub(r"\x1b\[[0-9;]*m", "", line).split()
        for line in log.read_text(errors="replace").splitlines()
        if "received first decoded video frame" in line
    ]
    if not frames:
        errors.append(f"{log} lacks decoder evidence")
    elif any("frame_format=CUDA" not in f or not {"hardware_surface=true", "hardware_decoded=true"}.intersection(f) for f in frames):
        errors.append(f"{log} contains a non-NVDEC decoder session")
    else:
        print(f"{log} confirmed {len(frames)} CUDA decoder sessions")

if errors:
    raise SystemExit("\n".join(errors))
