from collections.abc import Callable
from io import BytesIO
from itertools import groupby
from logging import getLogger
from multiprocessing.connection import Connection

import cv2
import msgspec
import numpy as np
import torch
from PIL import Image
from transformers import (
    PPOCRV5ServerDetImageProcessor,
    PPOCRV6SmallDetForObjectDetection,
    PPOCRV6SmallRecForTextRecognition,
    PPOCRV6SmallRecImageProcessor,
)

from api.media import load_image
from api.model_progress import stream_model_progress
from api.ocr import CPU_THREADS, Error, Line, Progress, Result, Token
from api.tts.errors import log_failure, public_error_message

DETECTOR = "PaddlePaddle/PP-OCRv6_small_det_safetensors"
DETECTOR_REVISION = "eae2ee920a39fb3087637d3dbb58df1896ec1f24"
RECOGNIZER = "PaddlePaddle/PP-OCRv6_small_rec_safetensors"
RECOGNIZER_REVISION = "fe049fb103f57443fe8840c54ed06b702f3c1de5"
MAX_IMAGE_PIXELS = 8192 * 4320
DETECTION_SIDE = 1536
MAX_DETECTIONS = 256
MIN_RECOGNITION_SCORE = 0.6
logger = getLogger("shrimply.ocr")


def crop_line(image: np.ndarray, quad: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    top_left, top_right, bottom_right, bottom_left = quad
    width = max(1, round(max(
        np.linalg.norm(top_right - top_left),
        np.linalg.norm(bottom_right - bottom_left),
    )))
    height = max(1, round(max(
        np.linalg.norm(bottom_left - top_left),
        np.linalg.norm(bottom_right - top_right),
    )))
    corners = np.array([[0, 0], [width, 0], [width, height], [0, height]], dtype=np.float32)
    matrix = cv2.getPerspectiveTransform(quad, corners)
    crop = cv2.warpPerspective(image, matrix, (width, height), borderMode=cv2.BORDER_REPLICATE)
    if height >= width * 1.5:
        return np.rot90(crop).copy(), np.roll(quad, -1, axis=0)
    return crop, quad


def decode_tokens(
    prediction: torch.Tensor, characters: list[str], visible_steps: float
) -> list[Token]:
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
    tokens = []
    for i, (text, left, right, _) in enumerate(runs):
        start = (runs[i - 1][2] + left) / 2 if i else left
        end = (right + runs[i + 1][1]) / 2 if i + 1 < len(runs) else right
        tokens.append(Token(
            text=text, start=start / visible_steps, end=min(end / visible_steps, 1.0)
        ))
    return tokens


def reading_order(lines: list[Line]) -> list[Line]:
    bounds = []
    for line in lines:
        xs, ys = zip(*line.quad, strict=True)
        bounds.append((line, min(xs), min(ys), max(ys)))
    bounds.sort(key=lambda item: item[2] + item[3])
    row = -1
    row_top = row_bottom = 0.0
    for line, _, top, bottom in bounds:
        overlap = min(row_bottom, bottom) - max(row_top, top)
        same_row = overlap > 0.5 * min(row_bottom - row_top, bottom - top)
        if not same_row:
            row += 1
            row_top, row_bottom = top, bottom
        line.row = row
    bounds.sort(key=lambda item: (item[0].row, item[1]))
    return [line for line, *_ in bounds]


def load_model(device: str) -> Callable[[Image.Image], Result]:
    detector_input = PPOCRV5ServerDetImageProcessor.from_pretrained(
        DETECTOR, revision=DETECTOR_REVISION, limit_type="max",
        limit_side_len=DETECTION_SIDE,
    )
    detector = PPOCRV6SmallDetForObjectDetection.from_pretrained(
        DETECTOR, revision=DETECTOR_REVISION, use_safetensors=True, device_map=device
    )
    recognizer_input = PPOCRV6SmallRecImageProcessor.from_pretrained(
        RECOGNIZER, revision=RECOGNIZER_REVISION
    )
    recognizer = PPOCRV6SmallRecForTextRecognition.from_pretrained(
        RECOGNIZER, revision=RECOGNIZER_REVISION, use_safetensors=True, device_map=device
    )

    @torch.inference_mode()
    def recognize(image: Image.Image) -> Result:
        inputs = detector_input(images=image, return_tensors="pt")
        output = detector(inputs.pixel_values.to(device))
        boxes = detector_input.post_process_object_detection(
            output, target_sizes=inputs.target_sizes, max_candidates=MAX_DETECTIONS
        )[0]["boxes"].cpu().numpy()
        pixels = np.asarray(image)
        size = np.array(image.size, dtype=np.float32)
        lines = []
        for box in boxes:
            crop, quad = crop_line(pixels, box.astype(np.float32))
            # CTC runs provide character locations along the rectified line.
            # Its right-hand padding is excluded when projecting onto the frame.
            inputs = recognizer_input(images=crop, return_tensors="pt")
            prediction = recognizer(inputs.pixel_values.to(device)).last_hidden_state[0]
            width = recognizer_input.get_target_size([torch.Size(crop.shape[:2])]).width
            visible_steps = prediction.shape[0] * width / inputs.pixel_values.shape[-1]
            tokens = decode_tokens(prediction, recognizer_input.character_list, visible_steps)
            if tokens:
                lines.append(Line(quad=(quad / size).tolist(), tokens=tokens))
        return Result(lines=reading_order(lines))

    return recognize


def run(connection: Connection, device: str) -> None:
    def send(event: Progress | Result | Error) -> None:
        connection.send_bytes(msgspec.msgpack.encode(event.model_dump()))

    torch.set_num_threads(CPU_THREADS)
    recognize = None
    with connection:
        while True:
            try:
                payload = connection.recv_bytes()
            except EOFError:
                return
            try:
                image = load_image(BytesIO(payload), max_pixels=MAX_IMAGE_PIXELS, matte="#808080")
            except (OSError, ValueError, Image.DecompressionBombError, Image.DecompressionBombWarning):
                send(Error(code="invalid_image", message="Could not read the preview image"))
                continue
            finally:
                del payload
            try:
                if recognize is None:
                    send(Progress(message="Loading OCR models…"))
                    with stream_model_progress(lambda message: send(Progress(message=message))):
                        recognize = load_model(device)
                send(Progress(message="Recognizing preview text…", running=True))
                send(recognize(image))
            except Exception as exception:
                log_failure(logger, "OCR failed", exception)
                send(Error(code="worker_failed", message=public_error_message(exception)))
                return
