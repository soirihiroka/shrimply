from __future__ import annotations

from dataclasses import dataclass
from fractions import Fraction

MODEL_ID = "MiniMaxAI/MiniMax-H3"
FPS = 24
MIN_DURATION = Fraction(5)
MAX_DURATION = Fraction(15)
FRAME_CHUNK = 17
FRAME_REMAINDER = 5
CANVAS_MULTIPLE = 32


def align_num_frames(duration: Fraction | int) -> int:
    duration = Fraction(duration)
    if not MIN_DURATION <= duration <= MAX_DURATION:
        raise ValueError("duration must be between 5 and 15 seconds")
    scaled = duration * FPS
    frames = -(-scaled.numerator // scaled.denominator)
    frames += (FRAME_REMAINDER - frames) % FRAME_CHUNK
    if Fraction(frames, FPS) > MAX_DURATION:
        raise ValueError("duration aligns beyond MiniMax H3's 15-second maximum")
    return frames


def validate_canvas(width: int, height: int) -> None:
    if width <= 0 or height <= 0:
        raise ValueError("width and height must be positive")
    if width % CANVAS_MULTIPLE or height % CANVAS_MULTIPLE:
        raise ValueError(f"width and height must be multiples of {CANVAS_MULTIPLE}")
    if not 0.25 <= width / height <= 4:
        raise ValueError("aspect ratio must be between 1:4 and 4:1")


@dataclass(frozen=True)
class ReferenceSpec:
    kind: str
    source: str


def validate_references(references: list[ReferenceSpec]) -> None:
    if not references:
        raise ValueError("ref2va requires at least one reference")
    if len(references) > 12:
        raise ValueError("H3 supports at most 12 total references")
    counts = {k: sum(r.kind == k for r in references) for k in ("image", "video", "audio")}
    for kind, limit in (("image", 9), ("video", 3), ("audio", 3)):
        if counts[kind] > limit:
            raise ValueError(f"H3 supports at most {limit} {kind} references")
    if counts["audio"] == len(references):
        raise ValueError("audio references cannot be the only reference modality")
