import logging

from fastapi import Request
from fastapi.responses import Response

from api import handle_msgpack_job, pneuma
from api.pneuma.protocol import CONVERSION_REQUEST_VALIDATOR, ErrorEvent

logger = logging.getLogger("shrimply.server")
MAXIMUM_REQUEST_BYTES = 65 * 1024 * 1024


async def handle_request(request: Request) -> Response:
    return await handle_msgpack_job(
        request,
        operation="Pneuma conversion",
        max_bytes=MAXIMUM_REQUEST_BYTES,
        label="Pneuma request",
        max_label="65 MiB",
        validator=CONVERSION_REQUEST_VALIDATOR,
        error_type=ErrorEvent,
        thread_name="pneuma-request",
        run_job=pneuma.convert,
        on_accepted=lambda client, req: logger.info(
            "Accepted Pneuma request from %s model=%s audio_bytes=%d",
            client,
            req.model,
            len(req.audio if isinstance(req.audio, bytes) else req.audio.data),
        ),
    )
