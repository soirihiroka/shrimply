from io import BytesIO
from itertools import batched, groupby
import logging

import numpy as np

from api import resource
from api.face import MAX_FRAMES, MODEL, Capture, Result
from api.face.landmarker import Channels, Native, Weights, reconstruct, weights
from api.media import load_image


def capture_frames(payload: tuple[Capture, resource.ManagedJob], w: Weights | Native, _send) -> Result:
    capture, job = payload

    def decoded():
        for encoded in capture.frames:
            job.check_cancelled()
            yield np.asarray(load_image(BytesIO(encoded), max_pixels=2048**2))

    frames: list[Channels | None] = []
    # Keep mixed resolutions in order and bound the number of pixels per batch.
    for (height, width, _), group in groupby(decoded(), key=lambda image: image.shape):
        count = min(MAX_FRAMES, MAX_FRAMES * 768**2 // (height * width))
        for images in batched(group, count, strict=False):
            job.check_cancelled()
            frames.extend(reconstruct(images, w))
    return Result(frames=frames)


def run(worker: resource.ModelWorker, device: str) -> None:
    resource.run_worker_loop(
        worker, device, worker_logger=logging.getLogger(__name__), label=MODEL,
        init=lambda _send: weights(device), handle=capture_frames, error_code="capture_failed", sanitize_errors=True,
    )
