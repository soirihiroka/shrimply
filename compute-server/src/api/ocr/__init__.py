import logging
import multiprocessing
import os
import tempfile
from collections.abc import Callable
from dataclasses import dataclass
from functools import partial
from http import HTTPStatus
from multiprocessing.connection import Connection
from multiprocessing.process import BaseProcess
from typing import Annotated, BinaryIO, Literal

import msgspec
from fastapi import Request
from fastapi.responses import Response
from pydantic import BaseModel, Field, TypeAdapter

from api import gpu, log_request, request_content_type, resource, respond_error, stream_events
from api.tts.errors import log_failure, public_error_message

MODEL = "PP-OCRv6-small"
MIB = 1024**2
MAXIMUM_PNG_BYTES = 64 * MIB
CPU_THREADS = min(2, os.process_cpu_count() or 1)
PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
PROFILE = resource.ResourceProfile(
    resident_ram=384 * MIB, resident_vram=64 * MIB,
    active_ram=512 * MIB, active_vram=384 * MIB, cpu_slots=CPU_THREADS,
)
logger = logging.getLogger("shrimply.ocr")
spawn_context = multiprocessing.get_context("spawn")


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


@dataclass(slots=True)
class Worker:
    key: resource.WorkerKey
    profile: resource.ResourceProfile
    process: BaseProcess
    connection: Connection
    state: resource.WorkerState = "loading"
    reusable: bool = True

    def healthy(self) -> bool:
        return self.process.is_alive() and not self.connection.closed

    def force_stop(self) -> None:
        if self.state == "ready":
            # Closing the pipe lets an idle worker exit and release Torch's
            # process resources before the forced termination fallback.
            self.connection.close()
            self.process.join(timeout=resource.WORKER_TERMINATION_GRACE_SECONDS)
        resource.force_stop_process(self.process, self.connection)
        self.state = "stopped"


def start_worker(key: resource.WorkerKey, profile: resource.ResourceProfile) -> Worker:
    parent, child = spawn_context.Pipe()
    process = spawn_context.Process(target=run_worker, args=(child, gpu.device), name="ocr")
    try:
        process.start()
    except Exception:
        parent.close()
        raise
    finally:
        child.close()
    return Worker(key, profile, process, parent)


def recognize(
    image: BinaryIO,
    job: resource.ManagedJob,
    send: Callable[[Result | Progress | Error | resource.QueuedEvent], None],
) -> None:
    key = resource.WorkerKey("ocr", MODEL)
    lease = resource.scheduler.acquire(
        job, key, PROFILE, lambda: start_worker(key, PROFILE), send
    )
    try:
        worker = lease.worker
        if not isinstance(worker, Worker):
            raise TypeError("Scheduler returned an invalid OCR worker")
        send(Progress(message="Preparing OCR…"))
        job.check_cancelled()
        worker.connection.send_bytes(image.read())
        while True:
            job.check_cancelled()
            if worker.connection.poll(resource.WORKER_POLL_SECONDS):
                event = WORKER_EVENT.validate_python(msgspec.msgpack.decode(worker.connection.recv_bytes()))
                if isinstance(event, Error) and event.code == "worker_failed":
                    lease.discard()
                elif isinstance(event, (Error, Result)):
                    lease.complete()
                elif event.running:
                    lease.set_state("running")
                send(event)
                if not isinstance(event, Progress):
                    return
            elif not worker.healthy():
                raise RuntimeError("OCR worker stopped unexpectedly")
    finally:
        lease.discard()


def failure(exception: Exception) -> Error:
    if isinstance(exception, resource.JobCancelled):
        return Error(code=exception.code, message=str(exception))
    log_failure(logger, "Preview OCR request failed", exception)
    return Error(code="worker_failed", message=public_error_message(exception))


async def handle_request(request: Request) -> Response:
    log_request(request, "preview OCR")
    if request_content_type(request) != "image/png":
        return respond_error(HTTPStatus.UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type", "Expected image/png")
    try:
        size = int(request.headers.get("content-length", ""))
    except ValueError:
        return respond_error(HTTPStatus.LENGTH_REQUIRED, "content_length_required", "A valid Content-Length header is required")
    if not 0 < size <= MAXIMUM_PNG_BYTES:
        return respond_error(HTTPStatus.REQUEST_ENTITY_TOO_LARGE, "invalid_content_length", "OCR image must be between 1 byte and 64 MiB")
    try:
        job = resource.register_job(request.headers.get(resource.JOB_HEADER))
    except resource.InvalidJobId as exception:
        return respond_error(HTTPStatus.BAD_REQUEST, "invalid_job_id", str(exception))
    except resource.DuplicateJobId as exception:
        return respond_error(HTTPStatus.CONFLICT, "duplicate_job_id", str(exception))
    except resource.JobCancelled as exception:
        return respond_error(HTTPStatus.CONFLICT, exception.code, str(exception))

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
            return respond_error(HTTPStatus.BAD_REQUEST, "invalid_image", "Expected a PNG image")
        image.seek(0)
        response = stream_events(
            partial(recognize, image, job), failure, "ocr-request", job, image.close
        )
        streaming = True
        return response
    except resource.JobCancelled as exception:
        return respond_error(HTTPStatus.CONFLICT, exception.code, str(exception))
    except resource.TemporaryStorageUnavailable as exception:
        return respond_error(HTTPStatus.INSUFFICIENT_STORAGE, "temporary_storage_unavailable", str(exception))
    except ValueError as exception:
        return respond_error(HTTPStatus.BAD_REQUEST, "invalid_content_length", str(exception))
    finally:
        if not streaming:
            if image is not None:
                image.close()
            resource.finish_job(job)
