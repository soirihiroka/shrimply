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
    pneuma,
    read_msgpack_request,
    resource,
    respond_error,
    stream_events,
)
from api.pneuma.protocol import CONVERSION_REQUEST_VALIDATOR, ErrorEvent
from api.tts.errors import log_failure, public_error_message

logger = logging.getLogger("shrimply.server")
MAXIMUM_REQUEST_BYTES = 65 * 1024 * 1024


async def handle_request(request: Request) -> Response:
    log_request(request, "Pneuma conversion")
    received = await read_msgpack_request(
        request,
        max_bytes=MAXIMUM_REQUEST_BYTES,
        label="Pneuma request",
        max_label="65 MiB",
    )
    if isinstance(received, Response):
        return received
    job, payload = received
    try:
        conversion_request = CONVERSION_REQUEST_VALIDATOR.validate_python(
            msgspec.msgpack.decode(payload)
        )
    except (msgspec.DecodeError, ValidationError) as exception:
        resource.finish_job(job)
        return respond_error(HTTPStatus.BAD_REQUEST, "invalid_request", str(exception))
    client = request.client.host if request.client is not None else "unknown"
    logger.info(
        "Accepted Pneuma request from %s model=%s audio_bytes=%d",
        client,
        conversion_request.model,
        len(
            conversion_request.audio
            if isinstance(conversion_request.audio, bytes)
            else conversion_request.audio.data
        ),
    )
    return stream_events(
        partial(pneuma.convert, conversion_request, job),
        failure_handler(
            job,
            logger,
            "Pneuma request",
            ErrorEvent,
            sanitize=public_error_message,
            log_error=log_failure,
        ),
        "pneuma-request",
        job,
    )
