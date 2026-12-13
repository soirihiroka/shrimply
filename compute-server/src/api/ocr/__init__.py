from collections.abc import Callable
from functools import partial
from http import HTTPStatus
import logging
import os
import tempfile
from typing import Annotated, BinaryIO, Literal

from fastapi import Request
from fastapi.responses import Response
import msgspec
from pydantic import BaseModel, Field, TypeAdapter

from api import (
    failure_handler,
    gpu,
    log_failure,
    log_request,
    parse_content_length,
    public_error_message,
    register_job_or_error,
    request_content_type,
    resource,
    respond_error,
    stream_body,
    stream_events,
)
from api.protocol import ErrorEvent as Error

MODEL = "PP-OCRv6-small"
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


def recognize(
    image: BinaryIO, job: resource.ManagedJob, send: Callable[[Result | Progress | Error | resource.QueuedEvent], None]
) -> None:
    key = resource.WorkerKey("ocr", MODEL)

    def attempt(lease: resource.WorkerLease, worker: resource.ManagedProcessWorker, _can_retry_oom: bool) -> bool:
        send(Progress(message="Preparing OCR…"))
        job.check_cancelled()
        worker.send_bytes(image.read())
        while True:
            event = worker.receive(job, lambda b: WORKER_EVENT.validate_python(msgspec.msgpack.decode(b)))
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
        lambda: resource.ManagedProcessWorker.spawn_module(
            key, PROFILE, "api.ocr.worker", (gpu.device,), name="ocr", label="OCR", graceful_on_ready=True
        ),
        send, attempt,
    )


async def handle_request(request: Request) -> Response:
    log_request(request, "preview OCR")
    if request_content_type(request) != "image/png":
        return respond_error(HTTPStatus.UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type", "Expected image/png")
    size = parse_content_length(
        request, max_bytes=MAXIMUM_PNG_BYTES, label="OCR image", max_label="64 MiB",
        too_large_status=HTTPStatus.REQUEST_ENTITY_TOO_LARGE,
    )
    if isinstance(size, Response):
        return size
    job = register_job_or_error(request)
    if isinstance(job, Response):
        return job
    image: BinaryIO | None = None
    streaming = False
    try:
        resource.scheduler.reserve_temporary(job, size)
        image = tempfile.TemporaryFile(prefix="shrimply-ocr-")
        await stream_body(request, job, size, image.write, label="OCR image")
        image.seek(0)
        if image.read(len(PNG_SIGNATURE)) != PNG_SIGNATURE:
            return respond_error(HTTPStatus.BAD_REQUEST, "invalid_image", "Expected a PNG image")
        image.seek(0)
        response = stream_events(
            partial(recognize, image, job),
            failure_handler(job, logger, "Preview OCR request", Error, sanitize=public_error_message, log_error=log_failure),
            "ocr-request", job, image.close,
        )
        streaming = True
        return response
    except resource.JobCancelled as exc:
        return respond_error(HTTPStatus.CONFLICT, exc.code, str(exc))
    except resource.TemporaryStorageUnavailable as exc:
        return respond_error(HTTPStatus.INSUFFICIENT_STORAGE, "temporary_storage_unavailable", str(exc))
    except ValueError as exc:
        return respond_error(HTTPStatus.BAD_REQUEST, "invalid_content_length", str(exc))
    finally:
        if not streaming:
            if image is not None:
                image.close()
            resource.finish_job(job)
