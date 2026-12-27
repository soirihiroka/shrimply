"""Batch capture produces rig-independent channels in source frame order."""

from collections.abc import Callable
from io import BytesIO
from itertools import batched, groupby
from threading import Lock
from typing import Literal

from fastapi import Request
from fastapi.responses import Response
import numpy as np
from pydantic import Field, TypeAdapter

from api import handle_msgpack_job, resource
from api.face.landmarker import Channels, reconstruct
from api.media import load_image
from api.protocol import ProtocolModel

MAX_FRAMES = 16


class Capture(ProtocolModel):
    frames: list[bytes] = Field(min_length=1, max_length=MAX_FRAMES)


class Result(ProtocolModel):
    kind: Literal["result"] = "result"
    frames: list[Channels | None]


# Bound GPU memory to one batch across concurrent capture jobs.
_inference = Lock()


def run(capture: Capture, job: resource.ManagedJob, send: Callable[[Result], None]) -> None:
    def decoded():
        for encoded in capture.frames:
            job.check_cancelled()
            yield np.asarray(load_image(BytesIO(encoded), max_pixels=2048**2))

    frames: list[Channels | None] = []
    # Consecutive frames normally have the same dimensions. Keep mixed requests in order.
    with _inference:
        for (height, width, _), group in groupby(decoded(), key=lambda image: image.shape):
            # Keep a full batch of editor proxies together and split larger inputs.
            count = min(MAX_FRAMES, MAX_FRAMES * 768**2 // (height * width))
            for images in batched(group, count, strict=False):
                job.check_cancelled()
                frames.extend(reconstruct(images))
    job.check_cancelled()
    send(Result(frames=frames))


async def handle_request(request: Request) -> Response:
    return await handle_msgpack_job(
        request, operation="face capture", label="face capture", max_bytes=16 * 1024**2, max_label="16 MiB",
        validator=TypeAdapter(Capture), thread_name="face-capture", run_job=run,
    )
