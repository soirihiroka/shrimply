import logging
from functools import partial
from http import HTTPStatus

import msgspec
from fastapi import Request
from fastapi.responses import Response
from pydantic import ValidationError

from api import (
    failure_handler,
    gpu,
    log_request,
    read_msgpack_request,
    resource,
    respond_error,
    stream_events,
)
from api.tts.errors import log_failure, public_error_message
from api.video_generation import generate
from api.video_generation.protocol import ErrorEvent, GENERATION_REQUEST_VALIDATOR
from api.video_generation.requests import validate_inputs

logger = logging.getLogger("shrimply.server")
MAXIMUM_REQUEST_BYTES = 513 * 1024 * 1024


def _require_cuda() -> Response | None:
    if not gpu.device.startswith("cuda:"):
        return respond_error(
            HTTPStatus.SERVICE_UNAVAILABLE,
            "cuda_required",
            "Video generation requires a selected CUDA device",
        )
    return None


async def handle_request(request: Request) -> Response:
    log_request(request, "video generation")
    received = await read_msgpack_request(
        request,
        max_bytes=MAXIMUM_REQUEST_BYTES,
        label="Video-generation request",
        max_label="513 MiB",
        precheck=_require_cuda,
    )
    if isinstance(received, Response):
        return received
    job, payload = received
    try:
        generation_request = GENERATION_REQUEST_VALIDATOR.validate_python(
            msgspec.msgpack.decode(payload)
        )
        validate_inputs(generation_request)
    except (msgspec.DecodeError, ValidationError, ValueError) as exception:
        resource.finish_job(job)
        return respond_error(HTTPStatus.BAD_REQUEST, "invalid_request", str(exception))
    client = request.client.host if request.client is not None else "unknown"
    logger.info(
        "Accepted video-generation request from %s model=%s",
        client,
        generation_request.model,
    )
    return stream_events(
        partial(generate, job, generation_request),
        failure_handler(
            job,
            logger,
            "Video-generation request",
            ErrorEvent,
            sanitize=public_error_message,
            log_error=log_failure,
        ),
        "video-generation-request",
        job,
    )
