import asyncio
import logging
import os
from functools import partial
from http import HTTPStatus
from pathlib import Path

import msgspec
from fastapi import Request
from fastapi.responses import Response
from pydantic import ValidationError

from api import (
    client_host,
    failure_handler,
    log_request,
    parse_content_length,
    register_job_or_error,
    request_content_type,
    resource,
    respond_error,
    stream_events,
    stream_to_tempfile,
    stt,
)
from api.stt.protocol import (
    ErrorEvent,
    MODEL_ID_VALIDATOR,
    ModelId,
    TRANSCRIPTION_REQUEST_VALIDATOR,
)
from api.stt.resources import MAXIMUM_AUDIO_BYTES

logger = logging.getLogger("shrimply.server")
MESSAGE_PACK_OVERHEAD_BYTES = 1024**2


def uploaded_model(path: str) -> ModelId:
    return TRANSCRIPTION_REQUEST_VALIDATOR.validate_python(
        msgspec.msgpack.decode(Path(path).read_bytes())
    ).model


async def handle_request(request: Request) -> Response:
    log_request(request, "speech-to-text")
    job = register_job_or_error(request)
    if isinstance(job, Response):
        return job

    def reject(response: Response, path: str | None = None) -> Response:
        if path is not None:
            os.unlink(path)
        resource.finish_job(job)
        return response

    content_type = request_content_type(request)
    if content_type not in ("application/octet-stream", "application/msgpack"):
        return reject(
            respond_error(
                HTTPStatus.UNSUPPORTED_MEDIA_TYPE,
                "unsupported_media_type",
                "Expected application/msgpack or application/octet-stream",
            )
        )
    message_pack = content_type == "application/msgpack"
    model_id: ModelId | None = None
    if not message_pack:
        model_values = request.query_params.getlist("model")
        if len(model_values) != 1:
            return reject(
                respond_error(
                    HTTPStatus.BAD_REQUEST,
                    "model_required",
                    "Exactly one speech-to-text model is required",
                )
            )
        try:
            model_id = MODEL_ID_VALIDATOR.validate_python(model_values[0])
        except ValidationError:
            return reject(
                respond_error(
                    HTTPStatus.BAD_REQUEST,
                    "unsupported_model",
                    f"Unsupported speech-to-text model: {model_values[0]}",
                )
            )
    max_req = MAXIMUM_AUDIO_BYTES + (MESSAGE_PACK_OVERHEAD_BYTES if message_pack else 0)
    content_length = parse_content_length(
        request, max_bytes=max_req, label="Audio request", max_label="512 MiB"
    )
    if isinstance(content_length, Response):
        return reject(content_length)
    path: str | None = None
    try:
        path = await stream_to_tempfile(
            request, job, content_length, prefix="shrimply-stt-", label="Audio"
        )
        if message_pack:
            model_id = await asyncio.to_thread(uploaded_model, path)
            job.check_cancelled()
    except resource.JobCancelled as exception:
        return reject(
            respond_error(HTTPStatus.CONFLICT, exception.code, str(exception)), path
        )
    except (msgspec.DecodeError, ValidationError) as exception:
        return reject(
            respond_error(HTTPStatus.BAD_REQUEST, "invalid_request", str(exception)), path
        )
    except ValueError as exception:
        return reject(
            respond_error(
                HTTPStatus.BAD_REQUEST, "invalid_content_length", str(exception)
            ),
            path,
        )
    except Exception:
        if path is not None:
            os.unlink(path)
        resource.finish_job(job)
        raise
    if not message_pack and content_length % 4 != 0:
        return reject(
            respond_error(
                HTTPStatus.BAD_REQUEST,
                "invalid_audio",
                "Audio length is not a multiple of one little-endian f32 sample",
            ),
            path,
        )
    assert model_id is not None and path is not None
    logger.info(
        "Accepted speech-to-text request from %s model=%s with %d audio bytes",
        client_host(request),
        model_id,
        content_length,
    )
    return stream_events(
        partial(
            stt.transcribe,
            model_id,
            path,
            content_length,
            job,
            message_pack=message_pack,
        ),
        failure_handler(job, logger, "Speech-to-text request", ErrorEvent),
        "stt-request",
        job,
        lambda: os.unlink(path),
    )
