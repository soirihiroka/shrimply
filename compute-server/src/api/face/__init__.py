"""Batch capture produces rig-independent channels in source frame order."""

from collections.abc import Callable
from threading import Lock
from typing import Literal

from fastapi import Request
from fastapi.responses import Response
import env
from pydantic import Field, TypeAdapter

from api import gpu, handle_msgpack_job, resource
from api.face.landmarker import Channels
from api.protocol import ErrorEvent, ProtocolModel

MAX_FRAMES = 16


class Capture(ProtocolModel):
    frames: list[bytes] = Field(min_length=1, max_length=MAX_FRAMES)


class Result(ProtocolModel):
    kind: Literal["result"] = "result"
    frames: list[Channels | None]


MODEL = "MediaPipe Face Landmarker"
MIB = 1024**2
PROFILE = resource.ResourceProfile(64 * MIB, 192 * MIB, 256 * MIB, 768 * MIB)
WORKER_EVENT = TypeAdapter(Result | ErrorEvent)

# Bound GPU memory to one batch across concurrent capture jobs.
_inference = Lock()


def run(capture: Capture, job: resource.ManagedJob, send: Callable[[Result], None]) -> None:
    key = resource.WorkerKey("mediapipe", MODEL, (("backend", env.INFERENCE_BACKEND),))

    def attempt(lease: resource.WorkerLease, worker: resource.ModelWorker, can_retry: bool) -> bool:
        lease.set_state("running")
        worker.requests.put((capture, job))
        event = worker.receive(job, WORKER_EVENT)
        if isinstance(event, ErrorEvent):
            if can_retry and event.code == gpu.OOM_CODE:
                return True
            raise RuntimeError(event.message)
        lease.complete()
        send(event)
        return False

    # The capture protocol only accepts a final result or an error.
    with _inference:
        resource.run_managed_job(
            job, key, PROFILE,
            lambda: resource.ModelWorker.start(key, PROFILE, "api.face.worker", (gpu.device,), name="mediapipe-478", label=MODEL),
            lambda _: None, attempt,
        )


async def handle_request(request: Request) -> Response:
    return await handle_msgpack_job(
        request, operation=MODEL, label=f"{MODEL} request", max_bytes=16 * 1024**2, max_label="16 MiB",
        validator=TypeAdapter(Capture), thread_name="mediapipe-478", run_job=run,
    )
