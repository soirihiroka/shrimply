from collections.abc import Callable
from io import BytesIO
from itertools import groupby
from logging import getLogger
from multiprocessing.connection import Connection

import cv2
import numpy as np
from PIL import Image
import torch
from transformers import (
    PPOCRV5ServerDetImageProcessor, PPOCRV6SmallDetForObjectDetection,
    PPOCRV6SmallRecForTextRecognition, PPOCRV6SmallRecImageProcessor,
)

from api.media import load_image
from api.model_progress import stream_model_progress
from api.ocr import CPU_THREADS, Error, Line, Progress, Result, Token
from api.resource import run_worker_loop

DETECTOR = "PaddlePaddle/PP-OCRv6_small_det_safetensors"
DETECTOR_REVISION = "eae2ee920a39fb3087637d3dbb58df1896ec1f24"
RECOGNIZER = "PaddlePaddle/PP-OCRv6_small_rec_safetensors"
RECOGNIZER_REVISION = "fe049fb103f57443fe8840c54ed06b702f3c1de5"
MAX_IMAGE_PIXELS = 8192 * 4320
DETECTION_SIDE = 1536
MAX_DETECTIONS = 256
MIN_RECOGNITION_SCORE = 0.6
logger = getLogger("shrimply.ocr")
UNIT_QUAD = np.array([[0, 0], [1, 0], [1, 1], [0, 1]], dtype=np.float32)
INK_NEIGHBORHOOD = np.ones((3, 3), dtype=np.uint8)


def crop_line(image: np.ndarray, quad: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    tl, tr, br, bl = quad
    width = max(1, round(max(np.linalg.norm(tr - tl), np.linalg.norm(br - bl))))
    height = max(1, round(max(np.linalg.norm(bl - tl), np.linalg.norm(br - tr))))
    corners = UNIT_QUAD * np.array([width, height], dtype=np.float32)
    crop = cv2.warpPerspective(image, cv2.getPerspectiveTransform(quad, corners), (width, height), borderMode=cv2.BORDER_REPLICATE)
    return (np.rot90(crop).copy(), np.roll(quad, -1, axis=0)) if height >= width * 1.5 else (crop, quad)


def decode_tokens(prediction: torch.Tensor, characters: list[str], visible_steps: float) -> list[Token]:
    probabilities, indices = prediction.float().max(dim=-1)
    scores = probabilities.tolist()
    runs = []
    for index, run in groupby(enumerate(indices.tolist()), key=lambda entry: entry[1]):
        steps = [step for step, _ in run]
        if index and steps[0] < visible_steps:
            start, end = steps[0], steps[-1] + 1
            runs.append((characters[index], start, end, max(scores[start:end])))
    if not runs or sum(run[3] for run in runs) < MIN_RECOGNITION_SCORE * len(runs):
        return []
    first = next((i for i, run in enumerate(runs) if run[0].strip()), len(runs))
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
    if any(not token.text.strip() for token in tokens):
        return None
    height, width = gray.shape
    matches = []
    for signal in (gray, 255 - gray):
        median, upper = np.quantile(signal, [0.5, 0.8])
        _, labels, stats, _ = cv2.connectedComponentsWithStats((signal >= max(median + 24, upper - 5)).astype(np.uint8))
        x, y, w, h, area = stats.T
        detached = (x > 0) & (y > 0) & (x + w < width) & (y + h < height)
        foreground = (detached & (area >= max(4, height * height / 200)))[labels]
        transitions = np.flatnonzero(np.diff(foreground.any(axis=0), prepend=False, append=False))
        if transitions.size != 2 * len(tokens):
            continue
        starts, ends = transitions[::2], transitions[1::2]
        estimates = np.array([(token.start + token.end) * width / 2 for token in tokens])
        if np.any(np.abs((starts + ends) / 2 - estimates) > height / 2):
            continue
        bounds = [int(starts[0]), *((ends[:-1] + starts[1:]) // 2).tolist(), int(ends[-1])]
        matches.append((foreground, bounds))
    return matches[0] if len(matches) == 1 else None


def bounds_from_projection(foreground: np.ndarray, tokens: list[Token]) -> list[int] | None:
    width = foreground.shape[1]
    columns = foreground.sum(axis=0, dtype=np.int32)
    xs = np.flatnonzero(columns)
    left, right = int(xs[0]), int(xs[-1]) + 1
    edges = np.minimum(columns[:-1], columns[1:])
    bounds = [left]
    for before, after in zip(tokens, tokens[1:]):
        lo = max(bounds[-1] + 1, int((before.start + before.end) * width / 2) + 1)
        hi = min(right, int(np.ceil((after.start + after.end) * width / 2)))
        if lo >= hi:
            return None
        estimate = (before.end + after.start) * width / 2
        bounds.append(min(range(lo, hi), key=lambda x: (edges[x - 1], abs(x - estimate))))
    bounds.append(right)
    if any(token.text.strip() and not columns[s:e].any() for token, s, e in zip(tokens, bounds[:-1], bounds[1:], strict=True)):
        return None
    return bounds


def refine_bounds(crop: np.ndarray, quad: np.ndarray, tokens: list[Token]) -> tuple[np.ndarray, list[Token]]:
    height, width = crop.shape[:2]
    gray = cv2.cvtColor(crop, cv2.COLOR_RGB2GRAY)
    _, ink = cv2.threshold(gray, 0, 1, cv2.THRESH_BINARY | cv2.THRESH_OTSU)
    border = np.concatenate((ink[0], ink[-1], ink[:, 0], ink[:, -1]))
    if border.mean() > 0.5:
        ink, border = 1 - ink, 1 - border
    foreground = np.logical_and(ink, cv2.filter2D(ink, -1, INK_NEIGHBORHOOD) > 1)
    margin = height / 2
    foreground[:, : max(0, int(tokens[0].start * width - margin))] = False
    foreground[:, min(width, int(np.ceil(tokens[-1].end * width + margin))) :] = False
    bounds = bounds_from_projection(foreground, tokens) if border.mean() < foreground.mean() / 2 else None
    if bounds is None:
        if (detached := isolated_glyphs(gray, tokens)) is None:
            return quad, tokens
        foreground, bounds = detached
    ys = np.flatnonzero(foreground.any(axis=1))
    top, bottom = int(ys[0]), int(ys[-1]) + 1
    tight = UNIT_QUAD * np.array([1, (bottom - top) / height], dtype=np.float32)
    tight[:, 1] += top / height
    refined_quad = cv2.perspectiveTransform(tight[None], cv2.getPerspectiveTransform(UNIT_QUAD, quad))[0]
    return refined_quad, [Token(text=t.text, start=s / width, end=e / width) for t, s, e in zip(tokens, bounds[:-1], bounds[1:], strict=True)]


def reading_order(lines: list[Line]) -> list[Line]:
    bounds = [(line, min(xs), min(ys), max(ys)) for line in lines for xs, ys in [zip(*line.quad, strict=True)]]
    bounds.sort(key=lambda item: item[2] + item[3])
    row, row_top, row_bottom = -1, 0.0, 0.0
    for line, _, top, bottom in bounds:
        if min(row_bottom, bottom) - max(row_top, top) <= 0.5 * min(row_bottom - row_top, bottom - top):
            row += 1
            row_top, row_bottom = top, bottom
        line.row = row
    bounds.sort(key=lambda item: (item[0].row, item[1]))
    return [line for line, *_ in bounds]


def load_model(device: str) -> Callable[[Image.Image], Result]:
    det_in = PPOCRV5ServerDetImageProcessor.from_pretrained(DETECTOR, revision=DETECTOR_REVISION, limit_type="max", limit_side_len=DETECTION_SIDE)
    det = PPOCRV6SmallDetForObjectDetection.from_pretrained(DETECTOR, revision=DETECTOR_REVISION, use_safetensors=True, device_map=device)
    rec_in = PPOCRV6SmallRecImageProcessor.from_pretrained(RECOGNIZER, revision=RECOGNIZER_REVISION)
    rec = PPOCRV6SmallRecForTextRecognition.from_pretrained(RECOGNIZER, revision=RECOGNIZER_REVISION, use_safetensors=True, device_map=device)

    @torch.inference_mode()
    def recognize(image: Image.Image) -> Result:
        inputs = det_in(images=image, return_tensors="pt")
        boxes = det_in.post_process_object_detection(det(inputs.pixel_values.to(device)), target_sizes=inputs.target_sizes, max_candidates=MAX_DETECTIONS)[0]["boxes"].cpu().numpy()
        pixels, size = np.asarray(image), np.array(image.size, dtype=np.float32)
        lines = []
        for box in boxes:
            crop, quad = crop_line(pixels, box.astype(np.float32))
            r_in = rec_in(images=crop, return_tensors="pt")
            pred = rec(r_in.pixel_values.to(device)).last_hidden_state[0]
            width = rec_in.get_target_size([torch.Size(crop.shape[:2])]).width
            if tokens := decode_tokens(pred, rec_in.character_list, pred.shape[0] * width / r_in.pixel_values.shape[-1]):
                quad, tokens = refine_bounds(crop, quad, tokens)
                lines.append(Line(quad=np.clip(quad / size, 0, 1).tolist(), tokens=tokens))
        return Result(lines=reading_order(lines))

    return recognize


def run(connection: Connection, device: str) -> None:
    torch.set_num_threads(CPU_THREADS)
    recognize: Callable[[Image.Image], Result] | None = None

    def handle(payload: bytes, _state: None, send) -> None:
        nonlocal recognize
        try:
            image = load_image(BytesIO(payload), max_pixels=MAX_IMAGE_PIXELS, matte="#808080")
        except (OSError, ValueError, Image.DecompressionBombError, Image.DecompressionBombWarning):
            send(Error(code="invalid_image", message="Could not read the preview image"))
            return
        if recognize is None:
            send(Progress(message="Loading OCR models…"))
            with stream_model_progress(lambda msg: send(Progress(message=msg))):
                recognize = load_model(device)
        send(Progress(message="Recognizing preview text…", running=True))
        send(recognize(image))

    run_worker_loop(
        connection, device, worker_logger=logger, label="OCR",
        init=lambda _send: None, handle=handle,
        error_code="worker_failed", exit_on_error=True, sanitize_errors=True,
    )
