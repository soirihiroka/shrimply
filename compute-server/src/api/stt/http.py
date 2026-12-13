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
    failure_handler,
    log_request,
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
    uploaded = TRANSCRIPTION_REQUEST_VALIDATOR.validate_python(
        msgspec.msgpack.decode(Path(path).read_bytes())
    )
    return uploaded.model


async def handle_request(request: Request) -> Response:
    log_request(request, "speech-to-text")
    job = register_job_or_error(request)
    if isinstance(job, Response):
        return job

    def reject(response: Response) -> Response:
        resource.finish_job(job)
        return response

    content_type = request_content_type(request)
    model_id: ModelId | None = None
    message_pack = content_type == "application/msgpack"
    if content_type not in ("application/octet-stream", "application/msgpack"):
        return reject(
            respond_error(
                HTTPStatus.UNSUPPORTED_MEDIA_TYPE,
                "unsupported_media_type",
                "Expected application/msgpack or application/octet-stream",
            )
        )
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
    try:
        content_length = int(request.headers.get("content-length", ""))
    except ValueError:
        return reject(
            respond_error(
                HTTPStatus.LENGTH_REQUIRED,
                "content_length_required",
                "A valid Content-Length header is required",
            )
        )
    maximum_request = MAXIMUM_AUDIO_BYTES + (
        MESSAGE_PACK_OVERHEAD_BYTES if message_pack else 0
    )
    if content_length <= 0 or content_length > maximum_request:
        return reject(
            respond_error(
                HTTPStatus.BAD_REQUEST,
                "invalid_content_length",
                "Audio request exceeds the 512 MiB audio limit or is empty",
            )
        )
    try:
        path = await stream_to_tempfile(
            request,
            job,
            content_length,
            prefix="shrimply-stt-",
            label="Audio",
        )
    except resource.JobCancelled as exception:
        return reject(
            respond_error(HTTPStatus.CONFLICT, exception.code, str(exception))
        )
    except ValueError as exception:
        return reject(
            respond_error(
                HTTPStatus.BAD_REQUEST, "invalid_content_length", str(exception)
            )
        )
    except Exception:
        resource.finish_job(job)
        raise
    if message_pack:
        try:
            model_id = await asyncio.to_thread(uploaded_model, path)
            job.check_cancelled()
        except (msgspec.DecodeError, ValidationError) as exception:
            os.unlink(path)
            return reject(
                respond_error(HTTPStatus.BAD_REQUEST, "invalid_request", str(exception))
            )
        except resource.JobCancelled as exception:
            os.unlink(path)
            return reject(
                respond_error(HTTPStatus.CONFLICT, exception.code, str(exception))
            )
        except Exception:
            os.unlink(path)
            resource.finish_job(job)
            raise
    elif content_length % 4 != 0:
        os.unlink(path)
        return reject(
            respond_error(
                HTTPStatus.BAD_REQUEST,
                "invalid_audio",
                "Audio length is not a multiple of one little-endian f32 sample",
            )
        )
    assert model_id is not None
    client = request.client.host if request.client is not None else "unknown"
    logger.info(
        "Accepted speech-to-text request from %s model=%s with %d audio bytes",
        client,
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
