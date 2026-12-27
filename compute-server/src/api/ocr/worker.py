from collections.abc import Callable
from itertools import batched, groupby
from logging import getLogger
import json
import math
from pathlib import Path

import cv2
from huggingface_hub import hf_hub_download
import numpy as np
from PIL import Image
import torch

import env
from api import gpu
from api.media import load_image
from api.model_progress import stream_model_progress
from api.ocr import (
    DETECTION_SIDE, DETECTOR, DETECTOR_REVISION, MAX_IMAGE_PIXELS, RECOGNIZER, RECOGNIZER_REVISION,
    Error, Line, Progress, Result, Token, detector_size,
)
from api.resource import ModelWorker, run_worker_loop

MAX_DETECTIONS, MIN_RECOGNITION_SCORE = 256, 0.6
logger = getLogger("shrimply.ocr")
UNIT_QUAD = np.array([[0, 0], [1, 0], [1, 1], [0, 1]], dtype=np.float32)
INK_NEIGHBORHOOD = np.ones((3, 3), dtype=np.uint8)


def crop_line(image: np.ndarray, quad: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    tl, tr, br, bl = quad
    w = max(1, round(max(np.linalg.norm(tr - tl), np.linalg.norm(br - bl))))
    h = max(1, round(max(np.linalg.norm(bl - tl), np.linalg.norm(br - tr))))
    crop = cv2.warpPerspective(image, cv2.getPerspectiveTransform(quad, UNIT_QUAD * np.array([w, h], dtype=np.float32)), (w, h), borderMode=cv2.BORDER_REPLICATE)
    return (np.rot90(crop).copy(), np.roll(quad, -1, axis=0)) if h >= w * 1.5 else (crop, quad)


def decode_tokens(indices: list[int], scores: list[float], characters: list[str], visible_steps: float) -> list[Token]:
    runs = [
        (characters[idx], steps[0], steps[-1] + 1, max(scores[steps[0] : steps[-1] + 1]))
        for idx, run in groupby(enumerate(indices), key=lambda e: e[1])
        if idx and (steps := [s for s, _ in run])[0] < visible_steps
    ]
    if not runs or sum(r[3] for r in runs) < MIN_RECOGNITION_SCORE * len(runs):
        return []
    first = next((i for i, r in enumerate(runs) if r[0].strip()), len(runs))
    last = next((i + 1 for i in range(len(runs) - 1, -1, -1) if runs[i][0].strip()), first)
    runs = runs[first:last]
    return [
        Token(
            text=text,
            start=((runs[i - 1][2] + left) / 2 if i else left) / visible_steps,
            end=min(((right + runs[i + 1][1]) / 2 if i + 1 < len(runs) else right) / visible_steps, 1.0),
        )
        for i, (text, left, right, _) in enumerate(runs)
    ]


def isolated_glyphs(gray: np.ndarray, tokens: list[Token]) -> tuple[np.ndarray, list[int]] | None:
    if any(not t.text.strip() for t in tokens):
        return None
    h, w = gray.shape
    matches = []
    for signal in (gray, 255 - gray):
        median, upper = np.quantile(signal, [0.5, 0.8])
        _, labels, stats, _ = cv2.connectedComponentsWithStats((signal >= max(median + 24, upper - 5)).astype(np.uint8))
        x, y, bw, bh, area = stats.T
        fg = ((x > 0) & (y > 0) & (x + bw < w) & (y + bh < h) & (area >= max(4, h * h / 200)))[labels]
        trans = np.flatnonzero(np.diff(fg.any(axis=0), prepend=False, append=False))
        if trans.size != 2 * len(tokens):
            continue
        starts, ends = trans[::2], trans[1::2]
        if np.any(np.abs((starts + ends) / 2 - np.array([(t.start + t.end) * w / 2 for t in tokens])) > h / 2):
            continue
        matches.append((fg, [int(starts[0]), *((ends[:-1] + starts[1:]) // 2).tolist(), int(ends[-1])]))
    return matches[0] if len(matches) == 1 else None


def bounds_from_projection(foreground: np.ndarray, tokens: list[Token]) -> list[int] | None:
    w, cols = foreground.shape[1], foreground.sum(axis=0, dtype=np.int32)
    xs = np.flatnonzero(cols)
    left, right, edges = int(xs[0]), int(xs[-1]) + 1, np.minimum(cols[:-1], cols[1:])
    bounds = [left]
    for before, after in zip(tokens, tokens[1:], strict=False):
        lo, hi = max(bounds[-1] + 1, int((before.start + before.end) * w / 2) + 1), min(right, int(np.ceil((after.start + after.end) * w / 2)))
        if lo >= hi:
            return None
        est = (before.end + after.start) * w / 2
        bounds.append(min(range(lo, hi), key=lambda x: (edges[x - 1], abs(x - est))))
    bounds.append(right)
    return None if any(t.text.strip() and not cols[s:e].any() for t, s, e in zip(tokens, bounds[:-1], bounds[1:], strict=True)) else bounds


def refine_bounds(crop: np.ndarray, quad: np.ndarray, tokens: list[Token]) -> tuple[np.ndarray, list[Token]]:
    h, w = crop.shape[:2]
    gray = cv2.cvtColor(crop, cv2.COLOR_RGB2GRAY)
    _, ink = cv2.threshold(gray, 0, 1, cv2.THRESH_BINARY | cv2.THRESH_OTSU)
    border = np.concatenate((ink[0], ink[-1], ink[:, 0], ink[:, -1]))
    if border.mean() > 0.5:
        ink, border = 1 - ink, 1 - border
    fg = np.logical_and(ink, cv2.filter2D(ink, -1, INK_NEIGHBORHOOD) > 1)
    fg[:, : max(0, int(tokens[0].start * w - h / 2))] = False
    fg[:, min(w, int(np.ceil(tokens[-1].end * w + h / 2))) :] = False
    bounds = bounds_from_projection(fg, tokens) if border.mean() < fg.mean() / 2 else None
    if bounds is None:
        if (detached := isolated_glyphs(gray, tokens)) is None:
            return quad, tokens
        fg, bounds = detached
    ys = np.flatnonzero(fg.any(axis=1))
    top, bottom = int(ys[0]), int(ys[-1]) + 1
    tight = UNIT_QUAD * np.array([1, (bottom - top) / h], dtype=np.float32) + np.array([0, top / h], dtype=np.float32)
    return (
        cv2.perspectiveTransform(tight[None], cv2.getPerspectiveTransform(UNIT_QUAD, quad))[0],
        [Token(text=t.text, start=s / w, end=e / w) for t, s, e in zip(tokens, bounds[:-1], bounds[1:], strict=True)],
    )


def reading_order(lines: list[Line]) -> list[Line]:
    bounds = sorted(((ln, min(xs), min(ys), max(ys)) for ln in lines for xs, ys in [zip(*ln.quad, strict=True)]), key=lambda it: it[2] + it[3])
    row, row_top, row_bottom = -1, 0.0, 0.0
    for ln, _, top, bottom in bounds:
        if min(row_bottom, bottom) - max(row_top, top) <= 0.5 * min(row_bottom - row_top, bottom - top):
            row, row_top, row_bottom = row + 1, top, bottom
        ln.row = row
    return [ln for ln, *_ in sorted(bounds, key=lambda it: (it[0].row, it[1]))]


def detector_boxes(scores: np.ndarray, size: tuple[int, int]) -> np.ndarray:
    # The detector expands each minimum-area rectangle by 1.5 * area / perimeter.
    # For a rectangle, expanding both dimensions is equivalent to offsetting its edges.
    contours, _ = cv2.findContours((scores > 0.3).view(np.uint8), cv2.RETR_LIST, cv2.CHAIN_APPROX_SIMPLE)
    boxes = []
    for contour in contours[:MAX_DETECTIONS]:
        center, (w, h), angle = cv2.minAreaRect(contour)
        if min(w, h) < 3:
            continue
        box = cv2.boxPoints((center, (w, h), angle))
        lo = np.maximum(np.floor(box.min(axis=0)).astype(int), 0)
        x, y = lo
        right, bottom = np.ceil(box.max(axis=0)).astype(int) + 1
        patch = scores[y:bottom, x:right]
        mask = np.zeros(patch.shape, dtype=np.uint8)
        cv2.fillPoly(mask, [(box - lo).astype(np.int32)], 1)
        if cv2.mean(patch, mask)[0] < 0.6:
            continue
        extra = 1.5 * w * h / (w + h)
        if min(w, h) + extra < 5:
            continue
        corners = sorted(cv2.boxPoints((center, (w + extra, h + extra), angle)), key=lambda v: v[0])
        left, right = (sorted(pair, key=lambda v: v[1]) for pair in (corners[:2], corners[2:]))
        boxes.append([left[0], right[0], right[1], left[1]])
    coords = np.asarray(boxes, dtype=np.float32).reshape(-1, 4, 2)
    coords *= np.array(size, dtype=np.float32) / np.array(scores.shape[::-1], dtype=np.float32)
    return np.clip(np.rint(coords), 0, size).astype(np.float32)


def load_model(device: str) -> Callable[[Image.Image], Result]:
    native = det = rec = det_in = rec_in = None
    if env.INFERENCE_BACKEND == "native":
        load = gpu.native_factory("Ocr", device)
        config = json.loads(Path(hf_hub_download(RECOGNIZER, "preprocessor_config.json", revision=RECOGNIZER_REVISION)).read_bytes())
        height, pad, limit = config["size"]["height"], config["pad_size"]["width"], config["max_image_width"]
        characters = config["character_list"]
        native = load(
            detector=hf_hub_download(DETECTOR, "model.safetensors", revision=DETECTOR_REVISION),
            recognizer=hf_hub_download(RECOGNIZER, "model.safetensors", revision=RECOGNIZER_REVISION),
        )
    else:
        from transformers import (
            PPOCRV5ServerDetImageProcessor, PPOCRV6SmallDetForObjectDetection,
            PPOCRV6SmallRecForTextRecognition, PPOCRV6SmallRecImageProcessor,
        )
        det_in = PPOCRV5ServerDetImageProcessor.from_pretrained(DETECTOR, revision=DETECTOR_REVISION, limit_type="max", limit_side_len=DETECTION_SIDE)
        rec_in = PPOCRV6SmallRecImageProcessor.from_pretrained(RECOGNIZER, revision=RECOGNIZER_REVISION)
        height, pad, limit = rec_in.size["height"], rec_in.pad_size["width"], rec_in.max_image_width
        characters = rec_in.character_list
        # safetensors 0.8's PyTorch mmap path retains small allocations on every reload.
        det = PPOCRV6SmallDetForObjectDetection.from_pretrained(
            DETECTOR, revision=DETECTOR_REVISION, use_safetensors=True, device_map=device, disable_mmap=True,
        )
        rec = PPOCRV6SmallRecForTextRecognition.from_pretrained(
            RECOGNIZER, revision=RECOGNIZER_REVISION, use_safetensors=True, device_map=device, disable_mmap=True,
        )

    @torch.inference_mode()
    def recognize(image: Image.Image) -> Result:
        if native is not None:
            data = image.tobytes()
            pixels = np.frombuffer(data, dtype=np.uint8).reshape(image.height, image.width, 3)
            dw, dh = detector_size(image.size)
            raw = native.detect(data, image.width, dw, dh)
            boxes = detector_boxes(np.frombuffer(raw, dtype="<f4").reshape(dh, dw), image.size)
        else:
            assert det is not None and det_in is not None
            inputs = det_in(images=image, return_tensors="pt")
            result = det(inputs.pixel_values.to(device))
            boxes = det_in.post_process_object_detection(result, target_sizes=inputs.target_sizes, max_candidates=MAX_DETECTIONS)[0]["boxes"].cpu().numpy()
            pixels = np.asarray(image)
        size, lines = np.array(image.size, dtype=np.float32), []
        groups = {}
        for i, box in enumerate(boxes):
            crop, quad = crop_line(pixels, box.astype(np.float32))
            scaled = height * (crop.shape[1] / crop.shape[0])
            width = min(limit, math.ceil(scaled) if scaled <= pad else int(scaled))
            groups.setdefault(max(width, pad), []).append((i, crop, quad, width))
        batches = [
            (padded, batch)
            for padded, group in groups.items()
            for batch in batched(group, limit // padded if native is not None else 1, strict=False)
        ]
        results = None
        if native is not None and batches:
            results = iter(native.recognize([
                (padded, [cv2.resize(crop, (width, height), interpolation=cv2.INTER_LINEAR_EXACT).tobytes() for _, crop, _, width in batch])
                for padded, batch in batches
            ]))
        for padded, batch in batches:
            if results is not None:
                raw = next(results)
                pairs = np.frombuffer(raw, dtype="<f4").reshape(len(batch), -1, 2)
                indices, scores = pairs[:, :, 0].astype(np.int32).tolist(), pairs[:, :, 1].tolist()
            else:
                assert rec is not None and rec_in is not None
                inputs = rec_in(images=batch[0][1], return_tensors="pt")
                probs, ids = rec(inputs.pixel_values.to(device)).last_hidden_state.float().max(dim=-1)
                indices, scores = ids.tolist(), probs.tolist()
            for (i, crop, quad, width), ids, probs in zip(batch, indices, scores, strict=True):
                if tokens := decode_tokens(ids, probs, characters, len(ids) * width / padded):
                    quad, tokens = refine_bounds(crop, quad, tokens)
                    lines.append((i, Line(quad=np.clip(quad / size, 0, 1).tolist(), tokens=tokens)))
        return Result(lines=reading_order([line for _, line in sorted(lines)]))

    return recognize


def run(worker: ModelWorker, device: str) -> None:
    recognize: Callable[[Image.Image], Result] | None = None

    def handle(path: str, _state: None, send) -> Result | Error:
        nonlocal recognize
        try:
            image = load_image(path, max_pixels=MAX_IMAGE_PIXELS, matte="#808080")
        except (OSError, ValueError, Image.DecompressionBombError, Image.DecompressionBombWarning):
            return Error(code="invalid_image", message="Could not read the preview image")
        if recognize is None:
            send(Progress(message="Loading OCR models…"))
            with gpu.import_lock, stream_model_progress(lambda msg: send(Progress(message=msg))):
                recognize = load_model(device)
        send(Progress(message="Recognizing preview text…", running=True))
        return recognize(image)

    run_worker_loop(worker, device, worker_logger=logger, label="OCR", init=lambda _s: None, handle=handle, error_code="worker_failed", sanitize_errors=True)
