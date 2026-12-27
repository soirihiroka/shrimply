import asyncio
from collections.abc import AsyncIterator, Callable
from contextlib import ExitStack
from functools import partial
from http import HTTPStatus
import logging
import os
from queue import Empty, Full, Queue
import tempfile
from threading import Event, Thread
from time import monotonic_ns
import traceback
from typing import Any, TypeVar

from fastapi import Request
from fastapi.responses import Response, StreamingResponse
import msgspec
from pydantic import BaseModel, TypeAdapter, ValidationError
from starlette.types import Receive, Scope, Send

from api import gpu, resource
from api.protocol import ErrorEvent, encode_event

MESSAGE_PACK = "application/msgpack"
MESSAGE_PACK_STREAM = "application/x-msgpack-stream"
STREAM_HEADER_BYTES = 8
NANOSECONDS_PER_SECOND = 1_000_000_000
STREAM_KEEPALIVE_NS = 5 * NANOSECONDS_PER_SECOND
STREAM_QUEUE_POLL_SECONDS = 0.25
_MAX_PUBLIC_ERROR_LENGTH = 512
_CUDA_OOM_MESSAGE = "Not enough GPU memory for this request. Try a smaller model or lower precision."
request_logger = logging.getLogger("shrimply.server.request")
stream_logger = logging.getLogger("shrimply.server.stream")
server_logger = logging.getLogger("shrimply.server")

EventType = TypeVar("EventType", bound=BaseModel)
RequestType = TypeVar("RequestType")


def respond(response_status: HTTPStatus, value: BaseModel | dict[str, Any]) -> Response:
    payload = value.model_dump(mode="python", by_alias=True) if isinstance(value, BaseModel) else value
    return Response(content=msgspec.msgpack.encode(payload), status_code=response_status, media_type=MESSAGE_PACK, headers={"Cache-Control": "no-store"})


def respond_error(status: HTTPStatus, code: str, message: str) -> Response:
    return respond(status, {"error": {"code": code, "message": message}})


def request_content_type(request: Request) -> str:
    return request.headers.get("content-type", "").partition(";")[0].strip().lower()


def client_host(request: Request) -> str:
    return request.client.host if request.client is not None else "unknown"


def log_request(request: Request, operation: str) -> None:
    request_logger.info(
        "Received %s request method=%s path=%s client=%s content_length=%s content_type=%s",
        operation, request.method, request.url.path, client_host(request),
        request.headers.get("content-length", "missing"), request_content_type(request) or "missing",
    )


def public_error_message(exception: Exception) -> str:
    message = str(exception).strip()
    if gpu.is_out_of_memory(exception):
        return _CUDA_OOM_MESSAGE
    if not message or len(message) > _MAX_PUBLIC_ERROR_LENGTH or not message.isprintable():
        return f"{type(exception).__name__} details were omitted"
    return message


def log_failure(logger: logging.Logger, message: str, exception: Exception) -> None:
    if not (frames := traceback.extract_tb(exception.__traceback__)):
        logger.error("%s error_type=%s", message, type(exception).__name__)
    else:
        f = frames[-1]
        logger.error("%s error_type=%s source=%s:%d function=%s", message, type(exception).__name__, f.filename, f.lineno, f.name)


async def _stream_body(
    request: Request, job: resource.ManagedJob, remaining: int,
    write: Callable[[bytes], object], *, label: str, truncated_message: str | None = None,
) -> None:
    async for chunk in request.stream():
        job.check_cancelled()
        if len(chunk) > remaining:
            raise ValueError(f"{label} body exceeds Content-Length")
        write(chunk)
        remaining -= len(chunk)
    job.check_cancelled()
    if remaining:
        raise ValueError(truncated_message or f"{label} length does not match Content-Length")


def failure_handler(
    job: resource.ManagedJob, logger: logging.Logger, label: str, *, sanitize: bool = False
) -> Callable[[Exception], ErrorEvent]:
    def failure(exc: Exception) -> ErrorEvent:
        try:
            job.check_cancelled()
        except resource.JobCancelled as cancellation:
            exc = cancellation
        if isinstance(exc, resource.JobCancelled):
            return ErrorEvent(code=exc.code, message=str(exc))
        if sanitize:
            log_failure(logger, f"{label} failed", exc)
            return ErrorEvent(code="worker_failed", message=public_error_message(exc))
        logger.exception("%s failed", label)
        return ErrorEvent(code="worker_failed", message=str(exc))

    return failure


class _JobResponse(StreamingResponse):
    """Close even when sending headers fails before the body iterator starts."""

    def __init__(self, body: AsyncIterator[bytes], close: Callable[[], None]) -> None:
        super().__init__(body, media_type=MESSAGE_PACK_STREAM, headers={"Cache-Control": "no-store"})
        self._close = close

    async def __call__(self, scope: Scope, receive: Receive, send: Send) -> None:
        try:
            await super().__call__(scope, receive, send)
        finally:
            self._close()


def stream_events(
    run: Callable[[Callable[[EventType], None]], None],
    failure: Callable[[Exception], EventType],
    thread_name: str, job: resource.ManagedJob, cleanup: ExitStack,
) -> StreamingResponse:
    events: Queue[bytes | None] = Queue(maxsize=1)
    disconnected = Event()
    latest_keepalive: bytes | None = None
    stream_logger.info("Preparing event stream thread=%s", thread_name)

    def frame_for(event: EventType) -> bytes:
        payload = encode_event(event)
        stream_logger.debug("Queueing event thread=%s event=%s payload_bytes=%d", thread_name, type(event).__name__, len(payload))
        return len(payload).to_bytes(STREAM_HEADER_BYTES, "little") + payload

    def queue_frame(frame: bytes | None, check_cancelled: bool = True) -> None:
        while not disconnected.is_set():
            if check_cancelled:
                job.check_cancelled()
            try:
                events.put(frame, timeout=STREAM_QUEUE_POLL_SECONDS)
                return
            except Full:
                continue
        if frame is not None:
            raise OSError("Client disconnected")

    def send_event(event: EventType) -> None:
        nonlocal latest_keepalive
        job.check_cancelled()
        if disconnected.is_set():
            raise OSError("Client disconnected")
        kind = getattr(event, "kind", None)
        frame = frame_for(event)
        if kind in {"queued", "progress"}:
            latest_keepalive = frame
            try:
                events.put_nowait(frame)
            except Full:
                pass
        else:
            queue_frame(frame)
        if disconnected.is_set():
            raise OSError("Client disconnected")

    def work() -> None:
        stream_logger.info("Event worker started thread=%s", thread_name)
        try:
            run(send_event)
        except Exception as exc:
            if not disconnected.is_set():
                queue_frame(frame_for(failure(exc)), check_cancelled=False)
        finally:
            try:
                owned.close()
            finally:
                queue_frame(None, check_cancelled=False)
                stream_logger.info("Event worker finished thread=%s disconnected=%s", thread_name, disconnected.is_set())

    worker = Thread(target=work, name=thread_name, daemon=True)

    async def generate() -> AsyncIterator[bytes]:
        worker.start()
        next_ka = monotonic_ns() + STREAM_KEEPALIVE_NS
        while True:
            try:
                event = await asyncio.to_thread(events.get, timeout=max(0, next_ka - monotonic_ns()) / NANOSECONDS_PER_SECOND)
            except Empty:
                if (event := latest_keepalive) is None:
                    next_ka = monotonic_ns() + STREAM_KEEPALIVE_NS
                    continue
            if event is None:
                break
            stream_logger.debug("Sending event frame thread=%s frame_bytes=%d", thread_name, len(event))
            yield event
            next_ka = monotonic_ns() + STREAM_KEEPALIVE_NS

    def close() -> None:
        disconnected.set()
        if worker.ident is None:
            owned.close()
        else:
            # A cancelled await leaves the executor thread inside events.get.
            try:
                events.put_nowait(None)
            except Full:
                pass
            # Never cancel a new job that has reused this completed stream's ID.
            with resource.scheduler.lock:
                if resource.scheduler.jobs.get(job.id) is job:
                    resource.scheduler.cancel(job.id)
        stream_logger.info("Event stream closed thread=%s", thread_name)

    response = _JobResponse(generate(), close)
    owned = cleanup.pop_all()
    return response


async def _accept_job_stream(
    request: Request, cleanup: ExitStack, *, operation: str, content_types: tuple[str, ...], max_bytes: Callable[[str], int],
    label: str, max_label: str, missing_is_zero: bool, too_large_status: HTTPStatus,
    precheck: Callable[[Request, str], Response | None] | None,
    temp_multiplier: int, tempfile_prefix: str | None, truncated_message: str | None,
) -> tuple[resource.ManagedJob, str, int, str | bytes] | Response:
    log_request(request, operation)
    try:
        job = resource.register_job(request.headers.get(resource.JOB_HEADER))
    except resource.InvalidJobId as exc:
        return respond_error(HTTPStatus.BAD_REQUEST, "invalid_job_id", str(exc))
    except resource.DuplicateJobId as exc:
        return respond_error(HTTPStatus.CONFLICT, "duplicate_job_id", str(exc))
    except resource.JobCancelled as exc:
        return respond_error(HTTPStatus.CONFLICT, exc.code, str(exc))

    cleanup.callback(resource.finish_job, job)
    if (ctype := request_content_type(request)) not in content_types:
        return respond_error(HTTPStatus.UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type", f"Expected {' or '.join(content_types)}")
    if precheck is not None and (rejected := precheck(request, ctype)) is not None:
        return rejected
    try:
        content_length = int(request.headers.get("content-length", ""))
    except ValueError:
        if not missing_is_zero:
            return respond_error(HTTPStatus.LENGTH_REQUIRED, "content_length_required", "A valid Content-Length header is required")
        content_length = 0
    if not 0 < content_length <= max_bytes(ctype):
        return respond_error(too_large_status, "invalid_content_length", f"{label} must be between 1 byte and {max_label}")
    try:
        if temp_multiplier > 0:
            resource.scheduler.reserve_temporary(job, content_length * temp_multiplier)
    except resource.TemporaryStorageUnavailable as exc:
        return respond_error(HTTPStatus.INSUFFICIENT_STORAGE, "temporary_storage_unavailable", str(exc))
    try:
        if tempfile_prefix is not None:
            with tempfile.NamedTemporaryFile(prefix=tempfile_prefix, delete=False) as temp:
                path = temp.name
                cleanup.callback(os.unlink, path)
                await _stream_body(request, job, content_length, temp.write, label=label, truncated_message=truncated_message)
            return job, ctype, content_length, path
        received = bytearray()
        await _stream_body(request, job, content_length, received.extend, label=label, truncated_message=truncated_message)
        return job, ctype, content_length, bytes(received)
    except resource.JobCancelled as exc:
        return respond_error(HTTPStatus.CONFLICT, exc.code, str(exc))
    except ValueError as exc:
        return respond_error(HTTPStatus.BAD_REQUEST, "invalid_content_length", str(exc))


async def handle_msgpack_job(
    request: Request, *, operation: str, max_bytes: int, label: str, max_label: str,
    validator: TypeAdapter[RequestType], thread_name: str,
    run_job: Callable[[RequestType, resource.ManagedJob, Callable[[Any], None]], None],
    precheck: Callable[[], Response | None] | None = None,
    validate: Callable[[RequestType], None] | None = None,
    on_accepted: Callable[[str, RequestType], None] | None = None,
) -> Response:
    with ExitStack() as cleanup:
        accepted = await _accept_job_stream(
            request, cleanup, operation=operation, content_types=(MESSAGE_PACK,), max_bytes=lambda _c: max_bytes,
            label=label, max_label=max_label, missing_is_zero=False, too_large_status=HTTPStatus.BAD_REQUEST,
            precheck=(lambda _r, _c: precheck()) if precheck is not None else None,
            temp_multiplier=0, tempfile_prefix=None, truncated_message=None,
        )
        if isinstance(accepted, Response):
            return accepted
        job, _, _, payload = accepted
        assert isinstance(payload, bytes)
        try:
            parsed = validator.validate_python(msgspec.msgpack.decode(payload))
            if validate is not None:
                validate(parsed)
        except (msgspec.DecodeError, ValidationError, ValueError) as exc:
            return respond_error(HTTPStatus.BAD_REQUEST, "invalid_request", str(exc))
        if on_accepted is not None:
            on_accepted(client_host(request), parsed)
        return stream_events(partial(run_job, parsed, job), failure_handler(job, server_logger, label, sanitize=True), thread_name, job, cleanup)


async def handle_upload_job(
    request: Request, *, operation: str, content_types: str | tuple[str, ...], max_bytes: int | Callable[[str], int],
    label: str, max_label: str, prefix: str,
    read_header: Callable[[str, resource.ManagedJob, str, int], RequestType | Response],
    thread_name: str, run_job: Callable[[resource.ManagedJob, RequestType, str, int, Callable[[Any], None]], None],
    temp_multiplier: int = 1, missing_is_zero: bool = True,
    too_large_status: HTTPStatus = HTTPStatus.BAD_REQUEST, truncated_message: str | None = None,
    pre_stream_check: Callable[[Request, str], Response | None] | None = None,
    on_accepted: Callable[[str, resource.ManagedJob, RequestType, int], None] | None = None,
    sanitize_errors: bool = False, error_logger: logging.Logger = server_logger,
) -> Response:
    with ExitStack() as cleanup:
        accepted = await _accept_job_stream(
            request, cleanup, operation=operation,
            content_types=(content_types,) if isinstance(content_types, str) else content_types,
            max_bytes=max_bytes if callable(max_bytes) else (lambda _c: max_bytes),
            label=label, max_label=max_label, missing_is_zero=missing_is_zero,
            too_large_status=too_large_status, precheck=pre_stream_check,
            temp_multiplier=temp_multiplier, tempfile_prefix=prefix, truncated_message=truncated_message,
        )
        if isinstance(accepted, Response):
            return accepted
        job, ctype, content_length, path = accepted
        assert isinstance(path, str)

        try:
            parsed = await asyncio.to_thread(read_header, path, job, ctype, content_length)
            job.check_cancelled()
        except (ValueError, msgspec.DecodeError) as exc:
            return respond_error(HTTPStatus.BAD_REQUEST, "invalid_request", str(exc))
        except resource.JobCancelled as exc:
            return respond_error(HTTPStatus.CONFLICT, exc.code, str(exc))
        if isinstance(parsed, Response):
            return parsed
        if on_accepted is not None:
            on_accepted(client_host(request), job, parsed, content_length)
        return stream_events(
            partial(run_job, job, parsed, path, content_length),
            failure_handler(job, error_logger, label, sanitize=sanitize_errors),
            thread_name, job, cleanup,
        )


async def handle_archive_job(
    request: Request, *, service: resource.Service, module: str, operation: str, content_type: str,
    magic: bytes, max_header: int, max_frame: int, max_bytes: int, label: str, archive_label: str,
    prefix: str, thread_name: str, req_validator: TypeAdapter[Any], event_validator: TypeAdapter[Any],
    profile_for: Callable[[Any], resource.ResourceProfile], make_progress: Callable[[str, str], BaseModel],
    job_logger: logging.Logger, indexed: bool = False, temp_multiplier: int = 1,
    check_request: Callable[[Any], Response | None] | None = None,
) -> Response:
    from api.media import FrameArchive, scan_archive

    def read_header(path: str, job: resource.ManagedJob, _ctype: str, _size: int) -> FrameArchive[Any] | Response:
        archive = scan_archive(path, magic=magic, max_header=max_header, max_frame=max_frame, validator=req_validator, label=archive_label, indexed=indexed, check_cancelled=job.check_cancelled)
        return rejected if check_request is not None and (rejected := check_request(archive.request)) is not None else archive

    def run_job(job: resource.ManagedJob, archive: FrameArchive[Any], _path: str, _size: int, send: Callable[[Any], None]) -> None:
        parsed = archive.request
        resource.run_worker_job(
            job, resource.WorkerKey(service, parsed.model), profile_for(parsed.model), module, (parsed.model, gpu.device),
            name=f"{service}:{parsed.model}", label=label, model_id=parsed.model, payload_fn=lambda: archive,
            validator=event_validator, wait_ready=False, make_progress=make_progress, send_event=send, job_logger=job_logger,
        )

    return await handle_upload_job(
        request, operation=operation, content_types=content_type, max_bytes=max_bytes,
        label=f"{label} request", max_label="8 GiB", prefix=prefix, temp_multiplier=temp_multiplier,
        read_header=read_header, truncated_message=f"Truncated {label} request body", thread_name=thread_name,
        run_job=run_job,
        on_accepted=lambda client, job, archive, size: server_logger.info(
            "Accepted %s request from %s job_id=%s model=%s with %d archive bytes", label, client, job.id, archive.request.model, size
        ),
    )
