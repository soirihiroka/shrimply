import logging

from fastapi import Request
from fastapi.responses import Response

from api import handle_msgpack_job, tts
from api.tts.protocol import ErrorEvent, SYNTHESIS_REQUEST_VALIDATOR
from api.tts.requests import parse_request, request_text

logger = logging.getLogger("shrimply.server")
MAXIMUM_REQUEST_BYTES = 65 * 1024 * 1024


async def handle_request(request: Request) -> Response:
    return await handle_msgpack_job(
        request,
        operation="text-to-speech",
        max_bytes=MAXIMUM_REQUEST_BYTES,
        label="Speech request",
        max_label="65 MiB",
        validator=SYNTHESIS_REQUEST_VALIDATOR,
        error_type=ErrorEvent,
        thread_name="tts-request",
        run_job=tts.synthesize,
        validate=lambda req: (parse_request(req), None)[1],
        on_accepted=lambda client, req: logger.info(
            "Accepted text-to-speech request from %s model=%s text_length=%d",
            client,
            req.model,
            len(request_text(req)),
        ),
    )
