import logging
from functools import partial
from http import HTTPStatus

import msgspec
from fastapi import Request
from fastapi.responses import Response
from pydantic import ValidationError

from api import (
    failure_handler,
    log_request,
    read_msgpack_request,
    resource,
    respond_error,
    stream_events,
    tts,
)
from api.tts.errors import log_failure, public_error_message
from api.tts.protocol import ErrorEvent, SYNTHESIS_REQUEST_VALIDATOR
from api.tts.requests import parse_request, request_text

logger = logging.getLogger("shrimply.server")
MAXIMUM_REQUEST_BYTES = 65 * 1024 * 1024


async def handle_request(request: Request) -> Response:
    log_request(request, "text-to-speech")
    received = await read_msgpack_request(
        request,
        max_bytes=MAXIMUM_REQUEST_BYTES,
        label="Speech request",
        max_label="65 MiB",
    )
    if isinstance(received, Response):
        return received
    job, payload = received
    try:
        synthesis_request = SYNTHESIS_REQUEST_VALIDATOR.validate_python(
            msgspec.msgpack.decode(payload)
        )
        parse_request(synthesis_request)
    except (msgspec.DecodeError, ValidationError, ValueError) as exception:
        resource.finish_job(job)
        return respond_error(HTTPStatus.BAD_REQUEST, "invalid_request", str(exception))
    client = request.client.host if request.client is not None else "unknown"
    logger.info(
        "Accepted text-to-speech request from %s model=%s text_length=%d",
        client,
        synthesis_request.model,
        len(request_text(synthesis_request)),
    )
    return stream_events(
        partial(tts.synthesize, synthesis_request, job),
        failure_handler(
            job,
            logger,
            "Text-to-speech request",
            ErrorEvent,
            sanitize=public_error_message,
            log_error=log_failure,
        ),
        "tts-request",
        job,
    )
