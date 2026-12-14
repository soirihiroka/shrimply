from collections.abc import Callable
from http import HTTPStatus
import logging
import os
from pathlib import Path
from typing import Annotated, Literal

from fastapi import Request
from fastapi.responses import Response
from pydantic import BaseModel, Field, TypeAdapter

from api import gpu, handle_upload_job, resource, respond_error
from api.protocol import ErrorEvent as Error, decode_event

MODEL = "PP-OCRv6-small"
DETECTOR, DETECTOR_REVISION = "PaddlePaddle/PP-OCRv6_small_det_safetensors", "eae2ee920a39fb3087637d3dbb58df1896ec1f24"
RECOGNIZER, RECOGNIZER_REVISION = "PaddlePaddle/PP-OCRv6_small_rec_safetensors", "fe049fb103f57443fe8840c54ed06b702f3c1de5"
MIB = 1024**2
MAXIMUM_PNG_BYTES = 64 * MIB
CPU_THREADS = min(2, os.process_cpu_count() or 1)
PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
PROFILE = resource.ResourceProfile(384 * MIB, 64 * MIB, 512 * MIB, 384 * MIB, CPU_THREADS)
logger = logging.getLogger("shrimply.ocr")


class Token(BaseModel):
    text: str
    start: float
    end: float


class Line(BaseModel):
    row: int = 0
    quad: list[list[float]]
    tokens: list[Token]


class Result(BaseModel):
    kind: Literal["result"] = "result"
    lines: list[Line]


class Progress(BaseModel):
    kind: Literal["progress"] = "progress"
    message: str
    running: bool = False


WORKER_EVENT = TypeAdapter(Annotated[Result | Progress | Error, Field(discriminator="kind")])


def recognize(path: str, job: resource.ManagedJob, send: Callable[[Result | Progress | Error | resource.QueuedEvent], None]) -> None:
    key = resource.WorkerKey("ocr", MODEL)

    def attempt(lease: resource.WorkerLease, worker: resource.ManagedProcessWorker, _can_retry_oom: bool) -> bool:
        send(Progress(message="Preparing OCR…"))
        job.check_cancelled()
        worker.send_bytes(Path(path).read_bytes())
        while True:
            event = worker.receive(job, lambda b: decode_event(WORKER_EVENT, b))
            if isinstance(event, Error) and event.code == "worker_failed":
                lease.discard()
            elif isinstance(event, (Error, Result)):
                lease.complete()
            elif event.running:
                lease.set_state("running")
            send(event)
            if not isinstance(event, Progress):
                return False

    resource.run_managed_job(
        job, key, PROFILE,
        lambda: resource.ManagedProcessWorker.spawn_module(key, PROFILE, "api.ocr.worker", (gpu.device,), name="ocr", label="OCR", graceful_on_ready=True),
        send, attempt,
    )


def _check_png(path: str, _job: resource.ManagedJob, _ctype: str, _size: int) -> None | Response:
    with open(path, "rb") as file:
        if file.read(len(PNG_SIGNATURE)) != PNG_SIGNATURE:
            return respond_error(HTTPStatus.BAD_REQUEST, "invalid_image", "Expected a PNG image")
    return None


async def handle_request(request: Request) -> Response:
    return await handle_upload_job(
        request, operation="preview OCR", content_types="image/png", max_bytes=MAXIMUM_PNG_BYTES,
        label="OCR image", max_label="64 MiB", prefix="shrimply-ocr-",
        missing_is_zero=False, too_large_status=HTTPStatus.REQUEST_ENTITY_TOO_LARGE,
        read_header=_check_png, thread_name="ocr-request",
        run_job=lambda job, _parsed, path, _size, send: recognize(path, job, send),
        sanitize_errors=True, error_logger=logger,
    )
