import logging
import os
import tempfile
from collections.abc import Callable
from functools import partial
from http import HTTPStatus
from multiprocessing.connection import Connection
from typing import Annotated, BinaryIO, Literal

import msgspec
from fastapi import Request
from fastapi.responses import Response
from pydantic import BaseModel, Field, TypeAdapter

from api import (
    failure_handler,
    gpu,
    log_request,
    register_job_or_error,
    request_content_type,
    resource,
    respond_error,
    stream_events,
)
from api.tts.errors import log_failure, public_error_message

MODEL = "PP-OCRv6-small"
MIB = 1024**2
MAXIMUM_PNG_BYTES = 64 * MIB
CPU_THREADS = min(2, os.process_cpu_count() or 1)
PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
PROFILE = resource.ResourceProfile(
    resident_ram=384 * MIB,
    resident_vram=64 * MIB,
    active_ram=512 * MIB,
    active_vram=384 * MIB,
    cpu_slots=CPU_THREADS,
)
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


class Error(BaseModel):
    kind: Literal["error"] = "error"
    code: str
    message: str


WORKER_EVENT = TypeAdapter(Annotated[Result | Progress | Error, Field(discriminator="kind")])


def run_worker(connection: Connection, device: str) -> None:
    from api.ocr.worker import run

    run(connection, device)


def _decode_event(payload: bytes) -> Result | Progress | Error:
    return WORKER_EVENT.validate_python(msgspec.msgpack.decode(payload))


def recognize(
    image: BinaryIO,
    job: resource.ManagedJob,
    send: Callable[[Result | Progress | Error | resource.QueuedEvent], None],
) -> None:
    key = resource.WorkerKey("ocr", MODEL)

    def attempt(
        lease: resource.WorkerLease,
        worker: resource.ManagedProcessWorker,
        _can_retry_oom: bool,
    ) -> bool:
        send(Progress(message="Preparing OCR…"))
        job.check_cancelled()
        worker.send_bytes(image.read())
        while True:
            event = worker.receive(job, _decode_event)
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
        job,
        key,
        PROFILE,
        lambda: resource.ManagedProcessWorker.spawn(
            key,
            PROFILE,
            run_worker,
            (gpu.device,),
            name="ocr",
            label="OCR",
            graceful_on_ready=True,
        ),
        send,
        attempt,
    )


async def handle_request(request: Request) -> Response:
    log_request(request, "preview OCR")
    if request_content_type(request) != "image/png":
        return respond_error(
            HTTPStatus.UNSUPPORTED_MEDIA_TYPE,
            "unsupported_media_type",
            "Expected image/png",
        )
    try:
        size = int(request.headers.get("content-length", ""))
    except ValueError:
        return respond_error(
            HTTPStatus.LENGTH_REQUIRED,
            "content_length_required",
            "A valid Content-Length header is required",
        )
    if not 0 < size <= MAXIMUM_PNG_BYTES:
        return respond_error(
            HTTPStatus.REQUEST_ENTITY_TOO_LARGE,
            "invalid_content_length",
            "OCR image must be between 1 byte and 64 MiB",
        )
    job = register_job_or_error(request)
    if isinstance(job, Response):
        return job

    image: BinaryIO | None = None
    streaming = False
    try:
        resource.scheduler.reserve_temporary(job, size)
        image = tempfile.TemporaryFile(prefix="shrimply-ocr-")
        remaining = size
        async for chunk in request.stream():
            job.check_cancelled()
            if len(chunk) > remaining:
                raise ValueError("OCR image exceeds Content-Length")
            image.write(chunk)
            remaining -= len(chunk)
        if remaining:
            raise ValueError("OCR image length does not match Content-Length")
        image.seek(0)
        if image.read(len(PNG_SIGNATURE)) != PNG_SIGNATURE:
            return respond_error(
                HTTPStatus.BAD_REQUEST, "invalid_image", "Expected a PNG image"
            )
        image.seek(0)
        response = stream_events(
            partial(recognize, image, job),
            failure_handler(
                job,
                logger,
                "Preview OCR request",
                Error,
                sanitize=public_error_message,
                log_error=log_failure,
            ),
            "ocr-request",
            job,
            image.close,
        )
        streaming = True
        return response
    except resource.JobCancelled as exception:
        return respond_error(HTTPStatus.CONFLICT, exception.code, str(exception))
    except resource.TemporaryStorageUnavailable as exception:
        return respond_error(
            HTTPStatus.INSUFFICIENT_STORAGE,
            "temporary_storage_unavailable",
            str(exception),
        )
    except ValueError as exception:
        return respond_error(
            HTTPStatus.BAD_REQUEST, "invalid_content_length", str(exception)
        )
    finally:
        if not streaming:
            if image is not None:
                image.close()
            resource.finish_job(job)
