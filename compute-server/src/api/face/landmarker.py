"""BlazeFace detection and 478-point MediaPipe Face Landmarker via OpenCV DNN."""

from functools import cache
import math
from pathlib import Path

import cv2
import numpy as np

from api.protocol import ProtocolModel

WEIGHTS = Path(__file__).resolve().parents[3] / ".face-models"
DETECTOR = WEIGHTS / "face_detection_short_range.onnx"
LANDMARKER = WEIGHTS / "face_landmarker_Nx3x256x256.onnx"
CANONICAL = WEIGHTS / "canonical_face_model.obj"
# Forehead, eye corners, cheekbones and nose. Exclude the mobile jaw and lips.
POSE_POINTS = [10, 33, 133, 263, 362, 6, 168, 1, 4, 127, 356, 50, 280, 54, 284, 234, 454, 102, 331, 195, 197, 9]
CAPABILITY = "face:mediapipe-478"


def installed() -> bool:
    return all(path.is_file() for path in (DETECTOR, LANDMARKER, CANONICAL))


# Short-range detector uses two priors at stride 8 and six at stride 16.
ANCHORS = np.array([
    ((x + 0.5) * stride, (y + 0.5) * stride)
    for stride, count in ((8, 2), (16, 6))
    for y in range(128 // stride) for x in range(128 // stride) for _ in range(count)
], dtype=np.float32)


class Channels(ProtocolModel):
    head: tuple[float, float, float]
    blink: tuple[float, float]
    gaze: tuple[float, float]
    brow: tuple[float, float]
    mouth: tuple[float, float]


@cache
def networks():
    if not installed():
        raise RuntimeError("Missing capture weights. Run make face-models before starting the server.")
    return (
        cv2.dnn.readNetFromONNX(str(DETECTOR)),
        cv2.dnn.readNetFromONNX(str(LANDMARKER)),
    )


def reconstruct(rgb: np.ndarray) -> Channels | None:
    detector, landmarker = networks()
    height, width = rgb.shape[:2]
    scale = 128 / max(width, height)
    pad = (128 - np.array([width, height]) * scale) / 2
    transform = np.array([[scale, 0, pad[0]], [0, scale, pad[1]]])
    square = cv2.warpAffine(rgb, transform, (128, 128))
    detector.setInput(cv2.dnn.blobFromImage(square, 1 / 127.5, mean=(127.5,) * 3))
    raw, logits = detector.forward(["regressors", "scores"])
    boxes = raw[0, :, :8].reshape(-1, 4, 2).copy()
    boxes[:, [0, 2, 3]] += ANCHORS[:, None, :]
    scores = logits.ravel()
    best = int(scores.argmax())
    if scores[best] < 0:
        return None
    # Average nearby proposals for the strongest face to reduce crop jitter.
    distances = np.linalg.norm(boxes[:, 0] - boxes[best, 0], axis=1)
    keep = (scores >= 0) & (distances <= max(1, boxes[best, 1, 0] * 0.35))
    center, size, eye_a, eye_b = np.average(boxes[keep], axis=0, weights=1 / (1 + np.exp(-scores[keep])))
    roll = math.atan2(*(eye_b - eye_a)[::-1])
    center = (center - pad) / scale
    zoom = 256 * scale / max(1, 1.5 * float(size.max()))
    warp = cv2.getRotationMatrix2D(tuple(center), math.degrees(roll), zoom)
    warp[:, 2] += 128 - center
    crop = cv2.warpAffine(rgb, warp, (256, 256), borderMode=cv2.BORDER_REPLICATE)
    landmarker.setInput(cv2.dnn.blobFromImage(crop, 1 / 255))
    points, score = landmarker.forward(["landmarks", "score"])
    if score.item() < 0 or not np.isfinite(points).all():
        return None
    return channels(points[0], roll)


@cache
def reference() -> np.ndarray:
    vertices = [line.split()[1:] for line in CANONICAL.read_text().splitlines() if line.startswith("v ")]
    # Convert the canonical camera coordinates to image axes (down, away).
    return np.asarray(vertices, dtype=np.float32) * [1, -1, -1]


def channels(p: np.ndarray, roll: float) -> Channels:
    def distance(a: int, b: int) -> float:
        return float(np.linalg.norm(p[a] - p[b]))

    def clip(value: float, lower: float = -1.0) -> float:
        return max(lower, min(1.0, float(value)))

    # Fit a rigid rotation to the neutral mesh, independent of scale and translation.
    neutral = reference()
    base, observed = neutral[POSE_POINTS], p[POSE_POINTS]
    covariance = (base - base.mean(axis=0)).T @ (observed - observed.mean(axis=0))
    u, _, vt = np.linalg.svd(covariance)
    if np.linalg.det(u @ vt) < 0:
        u[:, -1] *= -1
    rotation = u @ vt
    yaw = math.asin(clip(rotation[0, 2]))
    pitch = math.atan2(rotation[1, 2], rotation[2, 2])
    tilt = roll + math.atan2(rotation[0, 1], rotation[0, 0])

    def eye(a: int, b: int, top: int, bottom: int, iris: int, brow: int):
        width = max(1.0, distance(a, b))
        gap = distance(top, bottom) / width
        center = (p[a] + p[b]) / 2
        gaze = ((p[iris] - center) @ rotation.T)[:2] / width
        rest = (neutral[a] + neutral[b]) / 2
        baseline = np.linalg.norm(neutral[brow] - rest) / np.linalg.norm(neutral[a] - neutral[b])
        lift = np.linalg.norm(p[brow] - center) / width - baseline
        return clip((0.28 - gap) / 0.21, 0), gaze, clip(lift * 4)

    left = eye(362, 263, 386, 374, 473, 334)
    right = eye(33, 133, 159, 145, 468, 105)
    gaze = (left[1] + right[1]) / 2
    width = max(1.0, distance(61, 291))
    return Channels(
        head=(clip(yaw / 0.7), clip(-pitch / 0.55), clip(tilt / 0.65)),
        blink=(left[0], right[0]),
        gaze=(clip(gaze[0] * 6), clip(-gaze[1] * 7)),
        brow=(left[2], right[2]),
        mouth=(clip(distance(13, 14) / width * 2.5, 0), clip((width / max(1.0, distance(33, 263)) - 0.53) * 6)),
    )
