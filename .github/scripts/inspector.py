"""Exercise the desktop inspector through the editor's stdin protocol."""

import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import time

binary = Path(sys.argv[1]).resolve()


def request(method, **args):
    print(json.dumps(dict(id=1, method=method, **args)), file=editor.stdin, flush=True)
    line = editor.stdout.readline()
    if not line:
        raise RuntimeError(f"Editor exited during {method} {args}")
    response = json.loads(line)
    if "error" in response:
        raise RuntimeError(response["error"])
    return response["result"]


def wait_for(selector):
    return request("wait_for", selector=selector, timeout_ms=30000)["bounds"]


def node(selector):
    wait_for(selector)
    return next(n for n in request("snapshot")["nodes"] if n["id"] == selector)


def scroll(pixels):
    request("scroll", target="inspector", delta=[0, pixels])


def exercise():
    x, y, _, _ = wait_for("timeline")
    request("click", target=[x + 250, y + 62])  # first video track
    wait_for("inspector.section.3")
    # Leave the closed Sharpen header just above the rounding boundary.
    _, top, _, height = wait_for("timeline-divider")
    request("drag", target="timeline-divider", delta=[0, 613 - (top + height / 2)])
    for name in ("Gaussian blur", "Sharpen"):
        scroll(-2000)
        request("click", target="inspector.add-modifier")
        wait_for("dropdown.search")
        request("type", text=name)
        assert node("dropdown.0")["name"] == name
        request("click", target="dropdown.0")

    scroll(-2000)
    blur = node("inspector.section.5")
    assert blur["name"] == "Gaussian blur"
    request("click", target=blur["id"])
    wait_for("property./modifiers/0/effect/effect/config/radius.0")
    time.sleep(0.25)  # let the 180 ms reveal finish before measuring the next card
    scroll(-2000)
    sharpen = node("inspector.section.6")
    assert sharpen["name"] == "Sharpen" and not sharpen["selected"]
    # At y=480.4, (y + header_height) - y rounds up in f32. A closed
    # card used to draw a nonexistent eighth row after the seven measured rows.
    target = 480.4 + 6  # disclosure button inset
    scroll(target - sharpen["bounds"][1])
    assert abs(node(sharpen["id"])["bounds"][1] - target) < 0.001
    request("click", target=sharpen["id"])
    assert node(sharpen["id"])["selected"]
    print("Inspector remained interactive after fractional scroll with both modifiers")


with TemporaryDirectory() as directory:
    root = Path(directory)
    for key in (
        "HOME",
        "XDG_CONFIG_HOME",
        "XDG_CACHE_HOME",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
    ):
        os.environ[key] = str(root / key)
    project = root / "test.shrimplydb"
    video = root / "clip.mp4"
    subprocess.run(
        [
            "ffmpeg",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=320x180:d=3",
            "-c:v",
            "mpeg4",
            video,
        ],
        check=True,
    )

    def cli(*args):
        subprocess.run(
            [binary, *args, "--project", project], check=True, stdout=subprocess.DEVNULL
        )

    cli("project", "create", "--name", "Inspector")
    try:
        cli(
            "clips",
            "insert-files",
            "--frame",
            "0",
            "--link",
            "--files",
            json.dumps([{"source": str(video)}]),
        )
        cli("project", "save")
    finally:
        cli("project", "close")
    with subprocess.Popen(
        [binary, project],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        text=True,
        env=dict(os.environ, SHRIMPLY_NORI_INSPECT="1", SHRIMPLY_NORI_THEME="adwaita"),
    ) as editor:
        try:
            exercise()
            request("close")
            if editor.wait(timeout=30):
                raise RuntimeError(f"Editor exited with {editor.returncode}")
        finally:
            if editor.poll() is None:
                editor.kill()
