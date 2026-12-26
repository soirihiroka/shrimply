"""Batch capture produces rig-independent channels in source frame order."""

from collections.abc import Callable
from io import BytesIO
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


class Capture(ProtocolModel):
    frames: list[bytes] = Field(min_length=1, max_length=16)


class Result(ProtocolModel):
    kind: Literal["result"] = "result"
    frames: list[Channels | None]


# OpenCV networks share mutable input and output buffers.
_inference = Lock()


def run(capture: Capture, job: resource.ManagedJob, send: Callable[[Result], None]) -> None:
    frames = []
    for encoded in capture.frames:
        job.check_cancelled()
        image = np.asarray(load_image(BytesIO(encoded), max_pixels=2048**2))
        with _inference:
            job.check_cancelled()
            frames.append(reconstruct(image))
    send(Result(frames=frames))


async def handle_request(request: Request) -> Response:
    return await handle_msgpack_job(
        request, operation="face capture", label="face capture", max_bytes=16 * 1024**2, max_label="16 MiB",
        validator=TypeAdapter(Capture), thread_name="face-capture", run_job=run,
    )
