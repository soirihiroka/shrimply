import logging
from http import HTTPStatus

from fastapi import Request
from fastapi.responses import Response

from api import gpu, handle_msgpack_job, respond_error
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
    return await handle_msgpack_job(
        request,
        operation="video generation",
        max_bytes=MAXIMUM_REQUEST_BYTES,
        label="Video-generation request",
        max_label="513 MiB",
        validator=GENERATION_REQUEST_VALIDATOR,
        error_type=ErrorEvent,
        thread_name="video-generation-request",
        run_job=lambda req, job, send: generate(job, req, send),
        precheck=_require_cuda,
        validate=validate_inputs,
        on_accepted=lambda client, req: logger.info(
            "Accepted video-generation request from %s model=%s", client, req.model
        ),
    )
