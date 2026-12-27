#!/usr/bin/env python3
"""Select CI platforms and verification depth for check.yml."""

import json
import os


def main() -> int:
    event = os.environ["EVENT_NAME"]
    ref_name = os.environ.get("REF_NAME", "")
    base_ref = os.environ.get("BASE_REF", "")
    labels = {
        label.strip()
        for label in os.environ.get("PR_LABELS", "").split(",")
        if label.strip()
    }
    requested = os.environ.get("INPUT_PLATFORMS", "")
    input_suite = os.environ.get("INPUT_SUITE", "")

    if event == "workflow_dispatch" and input_suite in ("check", "full"):
        suite = input_suite
    elif (event == "pull_request" and base_ref == "main") or (
        event in ("push", "workflow_dispatch") and ref_name == "main"
    ):
        suite = "full"
    else:
        suite = "check"

    if event == "workflow_dispatch":
        selected = (
            ["linux", "macos", "windows", "android"]
            if requested in ("", "all")
            else [requested]
        )
    elif suite == "full" or "check:all" in labels:
        selected = ["linux", "macos", "windows", "android"]
    else:
        selected = ["linux"]
        for extra in ("macos", "windows", "android"):
            if f"check:{extra}" in labels:
                selected.append(extra)

    linux_check = (
        "nix develop .#default --accept-flake-config --command make fmt-check nori-check ebi-check "
        'manim-python-check test "ARGS=-p shrimply-preview-render-core -p ika-video -p ika-compositing -p shrimply-audio-engine --lib playback"'
    )
    linux_full = (
        "nix develop .#default --accept-flake-config --command bash -euo pipefail -c '"
        "make fmt-check nori-check ebi-check manim-python-check project-server-check project-server-test && "
        'make test "ARGS=--workspace --exclude shrimply-editor-android --locked --no-fail-fast" && '
        'make test "ARGS=--manifest-path core/Cargo.toml --workspace --no-fail-fast" && '
        'make nori-build && timeout 180 xvfb-run -a -s "-screen 0 1920x1200x24" '
        'env LD_LIBRARY_PATH="$SHRIMPLY_FFMPEG_PREFIX/lib:$LD_LIBRARY_PATH" '
        'python3 .github/scripts/inspector.py "$CARGO_TARGET_DIR/debug/shrimply-nori"\''
    )
    macos_check = "make check"
    macos_full = (
        "make check && "
        'make test "ARGS=--workspace --exclude shrimply-editor-android --locked --no-fail-fast" && '
        'make test "ARGS=--manifest-path core/Cargo.toml --workspace --no-fail-fast"'
    )
    windows_check = (
        '$env:PATH += ";C:\\Program Files\\Git\\bin;C:\\Program Files\\Git\\usr\\bin"\n'
        "make check\n"
    )
    windows_full = (
        '$env:PATH += ";C:\\Program Files\\Git\\bin;C:\\Program Files\\Git\\usr\\bin"\n'
        "make check\n"
        "if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }\n"
        'make test "ARGS=--workspace --exclude shrimply-editor-android --locked --no-fail-fast"\n'
        "if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }\n"
        'make test "ARGS=--manifest-path core/Cargo.toml --workspace --no-fail-fast"\n'
        "if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }\n"
    )
    android_cmd = (
        'make android-check ANDROID_PROFILE=release ANDROID_SDK_ROOT="${ANDROID_HOME}"'
    )

    specs = {
        "linux": {
            "platform": "linux",
            "runner": "ubuntu-26.04",
            "timeout": 240,
            "command": linux_full if suite == "full" else linux_check,
        },
        "macos": {
            "platform": "macos",
            "runner": "macos-26",
            "timeout": 360,
            "command": macos_full if suite == "full" else macos_check,
        },
        "windows": {
            "platform": "windows",
            "runner": "windows-2022",
            "timeout": 240,
            "command": windows_full if suite == "full" else windows_check,
        },
        "android": {
            "platform": "android",
            "runner": "ubuntu-26.04",
            "timeout": 180,
            "command": android_cmd,
        },
    }
    print("run=true")
    print("matrix=" + json.dumps({"include": [specs[name] for name in selected]}))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
