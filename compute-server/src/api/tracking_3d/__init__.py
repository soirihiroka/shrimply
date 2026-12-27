from http import HTTPStatus
import logging

from fastapi import Request
from fastapi.responses import Response

import env
from api import gpu, handle_archive_job, resource, respond_error
from api.tracking_3d.protocol import (
    ANALYSIS_REQUEST_VALIDATOR, ARCHIVE_MAGIC, MAXIMUM_ARCHIVE_BYTES, MAXIMUM_HEADER_BYTES,
    MAXIMUM_JPEG_BYTES, AnalysisRequest, ProgressEvent, WORKER_EVENT_VALIDATOR,
)

logger = logging.getLogger("shrimply.3dtracking")
GIB = 1024**3
PROFILES = {
    "colmap/colmap": resource.ResourceProfile(active_vram=2 * GIB),
    "MIT-SPARK/VGGT-SLAM": resource.ResourceProfile(resident_vram=5 * GIB if env.INFERENCE_BACKEND == "native" else 1_256_537_516 * 2, active_vram=4 * GIB),
}


def _check_device(req: AnalysisRequest) -> Response | None:
    if req.model == "MIT-SPARK/VGGT-SLAM" and not gpu.device.startswith("cuda:"):
        return respond_error(HTTPStatus.BAD_REQUEST, "unsupported_device", "MIT-SPARK/VGGT-SLAM requires a CUDA compute device")
    return None


async def handle_request(request: Request) -> Response:
    return await handle_archive_job(
        request, service="3dtracking", module="api.tracking_3d.worker", operation="3D tracking analysis",
        content_type="application/x-shrimply-3dtracking-analysis", magic=ARCHIVE_MAGIC,
        max_header=MAXIMUM_HEADER_BYTES, max_frame=MAXIMUM_JPEG_BYTES, max_bytes=MAXIMUM_ARCHIVE_BYTES,
        label="3D tracking", archive_label="3D tracking", prefix="shrimply-3dtracking-", thread_name="3dtracking-request",
        req_validator=ANALYSIS_REQUEST_VALIDATOR, event_validator=WORKER_EVENT_VALIDATOR,
        profile_for=PROFILES.__getitem__, make_progress=lambda msg, _s: ProgressEvent(message=msg, completed_frames=0, total_frames=1),
        job_logger=logger, indexed=True, temp_multiplier=2, check_request=_check_device,
    )
