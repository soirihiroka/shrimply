import os
import re
import subprocess
from pathlib import Path
from PIL import Image

root = Path.cwd()
out = root / "chart-frames"
out.mkdir()
binary = root / "crates/ebi/target/debug/ebi"
env = {**os.environ, "WGPU_BACKEND": "vulkan", "XDG_RUNTIME_DIR": os.environ["RUNNER_TEMP"]}
scenes = {
    "functions-and-data": ("0s", "750ms", "1750ms", "2500ms", "3700ms"),
    "distributions": ("0s", "1000ms", "2490ms"),
}
for name, times in scenes.items():
    doc = (root / f"docs/source/ebi/charts/{name}.md").read_text()
    script = out / f"{name}.ebi"
    source = re.search(r"```ebi-demo-open\n(.*?)\n```", doc, re.S)[1]
    script.write_text(source)
    for time in times:
        image = out / f"{name}-{time}.png"
        subprocess.run([binary, "render", script, "--time", time, "--output", image,
                        "--width", "640", "--height", "360"], check=True, env=env)

def blue_pixels(path):
    with Image.open(path) as image:
        return sum(b > r + 35 and b > g + 20 for r, g, b, *_ in image.convert("RGB").getdata())

scatter = [blue_pixels(out / f"functions-and-data-{time}.png") for time in scenes["functions-and-data"]]
assert scatter[0] == 0 and 0 < scatter[1] < scatter[2] <= scatter[3] and scatter[4] == 0, scatter
assert blue_pixels(out / "distributions-1000ms.png") > 1000
print("Scatter blue pixels across timeline:", scatter)
