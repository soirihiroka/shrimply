"""Pin the offline capture models outside the source tree."""

import hashlib
from pathlib import Path
from urllib.request import urlopen

BASE = "https://github.com/yakhyo/mediapipe-face-mesh-onnx/releases/download/weights"
GEOMETRY = "https://raw.githubusercontent.com/google-ai-edge/mediapipe/v0.10.21/mediapipe/modules/face_geometry/data"
MODELS = {
    "canonical_face_model.obj": "8bac80443397e113f41a8b565ea72c59390bc031d9defab289dba7bc0c54e618",
    "face_detection_short_range.onnx": "2f2689b040becf555706d2cb978d2f0e3296ea82413734fba9a856c66c5f2b17",
    "face_landmarker_Nx3x256x256.onnx": "111795f8703cdeb6d0c68a9f3cc966a0f23f8786bb00f4577a11f461fc4276ac",
}

directory = Path(__file__).resolve().parents[1] / ".face-models"
directory.mkdir(parents=True, exist_ok=True)
for name, digest in MODELS.items():
    path = directory / name
    if path.exists() and hashlib.sha256(path.read_bytes()).hexdigest() == digest:
        continue
    source = GEOMETRY if name.endswith(".obj") else BASE
    with urlopen(f"{source}/{name}", timeout=60) as response:
        data = response.read()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"Invalid checksum for {name}")
    path.write_bytes(data)
