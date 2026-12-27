"""Native camera, depth and loop-closure inference for the VGGT-SLAM solver."""

from pathlib import Path

from huggingface_hub.constants import HF_HOME
import numpy as np
import torch

from api import gpu
from api.media import atomic_path


def _weights(source: Path) -> Path:
    # Hugging Face stores each model.pt under snapshots/<commit>/.
    output = Path(HF_HOME) / "shrimply-vggt" / f"{source.parent.name}-v1.safetensors"
    if not output.exists():
        from safetensors.torch import save_file

        state = torch.load(source, map_location="cpu", weights_only=True, mmap=True)
        with atomic_path(output) as tmp:
            save_file({k: v for k, v in state.items() if k.startswith(("aggregator.", "camera_head.", "depth_head."))}, str(tmp))
    return output


def load_vggt(device: torch.device, source: Path):
    model = gpu.native_factory("Vggt", device)(weights=_weights(source))

    def infer(images: torch.Tensor, compute_similarity: bool = False):
        images = images.unsqueeze(0) if images.ndim == 4 else images
        batch, frames, channels, height, width = images.shape
        if batch != 1 or channels != 3:
            raise ValueError("VGGT-SLAM expects a single RGB clip")
        pixels = images[0].permute(0, 2, 3, 1).to(device="cpu", dtype=torch.float32).numpy().tobytes()
        pose, depth, conf, ratio = model.predict(pixels, frames, height, width, compute_similarity)

        def tensor(raw: bytes, *shape: int) -> torch.Tensor:
            return torch.from_numpy(np.frombuffer(raw, dtype="<f4").copy()).view(1, *shape)

        return {
            "pose_enc": tensor(pose, frames, 9),
            "depth": tensor(depth, frames, height, width, 1),
            "depth_conf": tensor(conf, frames, height, width),
            "images": images,
            "image_match_ratio": ratio,
        }

    return infer
