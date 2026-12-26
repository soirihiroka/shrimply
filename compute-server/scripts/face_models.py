"""Pin the offline face capture checkpoint outside the source tree."""

import hashlib
from pathlib import Path
from urllib.request import urlopen

REVISION = "f787efc1ad99492ec7d5b6564c0dd6c48d84ee49"
SHA256 = "a98c4806081d40eba35102a0f6dc0000c2e1388b72cf24e691703d0605bd888a"
path = Path(__file__).resolve().parents[1] / ".face-models" / "mediapipe_face_fp32.safetensors"
if not path.exists() or hashlib.sha256(path.read_bytes()).hexdigest() != SHA256:
    with urlopen(f"https://huggingface.co/Comfy-Org/mediapipe/resolve/{REVISION}/detection/{path.name}", timeout=60) as response:
        data = response.read()
    if hashlib.sha256(data).hexdigest() != SHA256:
        raise ValueError(f"Invalid checksum for {path.name}")
    path.parent.mkdir(exist_ok=True)
    path.write_bytes(data)
