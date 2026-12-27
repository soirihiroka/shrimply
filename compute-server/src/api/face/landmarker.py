"""Batched inference for MediaPipe full-range detection, face mesh and blendshapes."""

from collections.abc import Callable
from pathlib import Path

import numpy as np
from safetensors.torch import load_file
import torch
from torch import Tensor
import torch.nn.functional as F

import env
from api import gpu
from api.protocol import ProtocolModel

WEIGHTS = Path(__file__).resolve().parents[3] / ".face-models" / "mediapipe_face_fp32.safetensors"
CAPABILITY = "face:mediapipe-478"
SIZE = 192
# Input order from MediaPipe's face_blendshapes_graph.cc.
EXPRESSION_POINTS = [
    0, 1, 4, 5, 6, 7, 8, 10, 13, 14, 17, 21, 33, 37, 39, 40, 46, 52, 53, 54, 55, 58, 61, 63, 65, 66, 67, 70,
    78, 80, 81, 82, 84, 87, 88, 91, 93, 95, 103, 105, 107, 109, 127, 132, 133, 136, 144, 145, 146, 148, 149, 150,
    152, 153, 154, 155, 157, 158, 159, 160, 161, 162, 163, 168, 172, 173, 176, 178, 181, 185, 191, 195, 197,
    234, 246, 249, 251, 263, 267, 269, 270, 276, 282, 283, 284, 285, 288, 291, 293, 295, 296, 297, 300, 308, 310,
    311, 312, 314, 317, 318, 321, 323, 324, 332, 334, 336, 338, 356, 361, 362, 365, 373, 374, 375, 377, 378, 379,
    380, 381, 382, 384, 385, 386, 387, 388, 389, 390, 397, 398, 400, 402, 405, 409, 415, 454, 466, 468, 469,
    470, 471, 472, 473, 474, 475, 476, 477,
]
# Rigid features for pose fitting. Exclude the mobile jaw and lips.
POSE_POINTS = [10, 33, 133, 263, 362, 6, 168, 1, 4, 127, 356, 50, 280, 54, 284, 234, 454, 102, 331, 195, 197, 9]
type Weights = dict[str, Tensor]
type Native = Callable[[bytes, int, int], bytes]


class Channels(ProtocolModel):
    head: tuple[float, float, float]
    blink: tuple[float, float]
    gaze: tuple[float, float]
    brow: tuple[float, float]
    mouth: tuple[float, float]


def weights(device: str) -> Weights | Native:
    if not WEIGHTS.is_file():
        raise RuntimeError("Missing capture weights. Run make face-models before starting the server.")
    if env.INFERENCE_BACKEND == "native":
        load = gpu.native_factory("MediaPipeFaceLandmarker", device)
        return load(weights=WEIGHTS, expression=EXPRESSION_POINTS, pose=POSE_POINTS).reconstruct
    w = load_file(str(WEIGHTS), device=device)
    w["expression_points"] = torch.tensor(EXPRESSION_POINTS, device=device)
    w["pose_points"] = torch.tensor(POSE_POINTS, device=device)
    neutral = w["canonical_vertices"][w["pose_points"]] * torch.tensor([1, -1, -1], device=device)
    w["neutral"] = neutral - neutral.mean(0)
    for name, size in (("grid", SIZE), ("anchors", SIZE // 4)):
        axis = (torch.arange(size, device=device) + 0.5) / size
        w[name] = torch.stack(torch.meshgrid(axis, axis, indexing="xy"), dim=-1)
    w["offsets"] = w.pop("anchors").view(-1, 1, 2) * neutral.new_tensor([1, 0, 1, 1]).view(1, 4, 1)
    return w


def conv(w: Weights, name: str, x: Tensor, stride: int = 1, padding: int = 0) -> Tensor:
    kernel = w[name + ".weight"]
    return F.conv2d(x, kernel, w[name + ".bias"], stride, padding, groups=x.size(1) // kernel.size(1))


def detect(w: Weights, image: Tensor) -> tuple[Tensor, Tensor]:
    def block(x: Tensor, name: str, stride: int = 1) -> Tensor:
        y = conv(w, name + ".dw1", x, stride, 1)
        y = conv(w, name + ".pw1", y).relu()
        y = conv(w, name + ".pw2", conv(w, name + ".dw2", y, padding=1))
        return (y + x if x.shape == y.shape else y).relu()

    x = conv(w, "detector_full.stem", image, 2, 1).relu()
    levels = []
    for i in range(15):
        x = block(x, f"detector_full.backbone.{i}", 2 if i in (2, 5, 8, 11) else 1)
        if i in (4, 7, 10):
            levels.append(x)
    x = conv(w, "detector_full.top_conv", x).relu()
    for level, skip in enumerate(reversed(levels)):
        x = F.interpolate(x, scale_factor=2.0, mode="bilinear", align_corners=False)
        x = x + conv(w, f"detector_full.lateral_convs.{2 - level}", skip).relu()
        for i in range(2 if level < 2 else 1):
            x = block(x, f"detector_full.decoder_levels.{level}.{i}")
        if level < 2:
            x = conv(w, f"detector_full.decoder_reduce_convs.{level}", x).relu()

    def head(name: str) -> Tensor:
        y = conv(w, f"detector_full.{name}_conv", x)
        y = conv(w, f"detector_full.{name}_dw", y, 2, 1)
        # The four subpixels precede the output channels in this checkpoint.
        n, _, h, width = y.shape
        return y.view(n, 2, 2, -1, h, width).permute(0, 4, 1, 5, 2, 3).reshape(n, -1, y.size(1) // 4)

    boxes = head("reg")[:, :, :8].unflatten(-1, (4, 2)) / SIZE
    boxes += w["offsets"]
    scores = head("cls").squeeze(-1)
    # Average nearby proposals for the strongest face to stabilize the crop.
    best = boxes[torch.arange(len(boxes), device=image.device), scores.argmax(1)]
    distance = (boxes[:, :, 0] - best[:, None, 0]).norm(dim=-1)
    keep = (scores >= 0) & (distance <= best[:, None, 1, 0] * 0.35)
    weight = F.normalize(scores.sigmoid() * keep, p=1, dim=1)
    return (boxes * weight[:, :, None, None]).sum(1), keep.any(1)


def mesh(w: Weights, crop: Tensor) -> tuple[Tensor, Tensor]:
    def block(x: Tensor, name: str, down: bool) -> Tensor:
        skip = F.max_pool2d(x, 2) if down else x
        y = conv(w, name + ".depthwise", F.pad(x, (0, 1, 0, 1)) if down else x, 2 if down else 1, 0 if down else 1)
        y = conv(w, name + ".pointwise", F.prelu(y, w[name + ".prelu_dwise.weight"]))
        if y.size(1) != skip.size(1):
            skip = F.pad(skip, (0, 0, 0, 0, 0, y.size(1) - skip.size(1)))
        return F.prelu(y + skip, w[name + ".prelu_out.weight"])

    x = F.prelu(conv(w, "mesh.stem", F.pad(crop, (0, 1, 0, 1)), 2), w["mesh.prelu_stem.weight"])
    for i in range(17):
        x = block(x, f"mesh.blocks.{i}", i % 3 == 2)
    x = F.prelu(conv(w, "mesh.head_reduce", x), w["mesh.prelu_head_reduce.weight"])
    x = block(x, "mesh.head_block", False)
    return conv(w, "mesh.head_landmarks", x).view(-1, 478, 3), conv(w, "mesh.head_presence", x).flatten()


def blendshapes(w: Weights, points: Tensor) -> Tensor:
    def linear(name: str, x: Tensor) -> Tensor:
        return F.linear(x, w[f"blendshapes.{name}.weight"], w[f"blendshapes.{name}.bias"])

    x = points[:, w["expression_points"], :2]
    x = x - x.mean(1, keepdim=True)
    x = x * (0.5 / x.norm(dim=-1, keepdim=True).mean(1, keepdim=True).clamp_min(1e-6))
    x = linear("token_embed", linear("token_reduce", x.transpose(1, 2)).transpose(1, 2))
    x = torch.cat((w["blendshapes.cls_token"].expand(len(x), -1, -1), x), dim=1)
    for i in range(4):
        for axis, kind in enumerate(("token", "channel"), start=1):
            name = f"blocks.{i}.{kind}_mlp"
            y = F.layer_norm(x, (x.size(-1),), w[f"blendshapes.blocks.{i}.ln{axis}.weight"], eps=1e-6)
            y = linear(name + "2", linear(name + "1", y.transpose(axis, 2)).relu())
            x = x + y.transpose(axis, 2)
    return linear("head", x[:, 0]).sigmoid()


def channels(covariance: Tensor, roll: Tensor, b: Tensor, valid: Tensor) -> list[Channels | None]:
    u, _, vt = torch.linalg.svd(covariance)
    u[:, :, -1] *= torch.linalg.det(u @ vt).sign()[:, None]
    rotation = u @ vt
    yaw = rotation[:, 0, 2].clamp(-1, 1).asin()
    pitch = torch.atan2(rotation[:, 1, 2], rotation[:, 2, 2])
    tilt = roll + torch.atan2(rotation[:, 0, 1], rotation[:, 0, 0])
    head = torch.stack((yaw / 0.7, -pitch / 0.55, tilt / 0.65), dim=1)

    # MediaPipe blendshape pairs are ordered left, right. Convert opposing
    # expressions to the signed controls expected by the puppet.
    blink = b[:, 9:11]
    gaze_x = (b[:, 15] + b[:, 14] - b[:, 13] - b[:, 16]) / 2
    gaze_y = (b[:, 17:19] - b[:, 11:13]).mean(1)
    brow = (b[:, 4:6] + b[:, 3:4]) / 2 - b[:, 1:3]
    wide = b[:, 44:48].sum(1) / 2 - b[:, 38] - b[:, 32]
    mouth = torch.stack((b[:, 25], wide), dim=1)
    values = torch.cat((head, blink, torch.stack((gaze_x, gaze_y), dim=1), brow, mouth), dim=1).clamp(-1, 1)
    valid &= values.isfinite().all(dim=1)
    return [
        Channels(head=(yaw, pitch, tilt), blink=(left, right), gaze=(x, y), brow=(bl, br), mouth=(jaw, wide)) if ok else None
        for ok, yaw, pitch, tilt, left, right, x, y, bl, br, jaw, wide in torch.cat((valid[:, None], values), dim=1).tolist()
    ]


@torch.inference_mode()
def reconstruct(images: tuple[np.ndarray, ...], w: Weights | Native) -> list[Channels | None]:
    if callable(w):
        height, width = images[0].shape[:2]
        raw = w(b"".join(memoryview(np.ascontiguousarray(image)) for image in images), width, height)
        # Only the 3×3 pose solve and channel mapping remain on the CPU.
        out = torch.frombuffer(bytearray(raw), dtype=torch.float32).view(len(images), -1)
        return channels(out[:, :9].reshape(-1, 3, 3), out[:, 9], out[:, 11:], out[:, 10].bool())

    image = torch.from_numpy(np.stack(images)).to(w["grid"].device, dtype=torch.float32).permute(0, 3, 1, 2).div_(255)
    height, width = image.shape[-2:]
    aspect = image.new_tensor([max(height, width) / width, max(height, width) / height])
    grid = w["grid"] * 2 - 1
    square = F.grid_sample(image, (grid * aspect).expand(len(image), -1, -1, -1), align_corners=False)
    boxes, detected = detect(w, square * 2 - 1)
    center, size, eye_a, eye_b = boxes.unbind(1)
    dx, dy = (eye_b - eye_a).unbind(1)
    roll = torch.atan2(dy, dx)
    c, s = roll.cos(), roll.sin()
    rotation = torch.stack((c, s, -s, c), dim=1).view(-1, 2, 2)
    local = (grid.view(-1, 2) @ rotation) * (1.5 * size.amax(1)[:, None, None])
    sample = (local + 2 * center[:, None] - 1) * aspect
    crop = F.grid_sample(image, sample.view(-1, SIZE, SIZE, 2), padding_mode="border", align_corners=False)
    points, score = mesh(w, crop)
    valid = detected & (score >= 0) & points.isfinite().all(dim=(1, 2))
    points = torch.where(valid[:, None, None], points, 0)
    observed = points[:, w["pose_points"]]
    covariance = w["neutral"].T @ (observed - observed.mean(1, keepdim=True))
    return channels(covariance, roll, blendshapes(w, points), valid)
