import logging

from fastapi import Request
from fastapi.responses import Response

import env
from api import gpu, handle_archive_job, resource
from api.sam2.protocol import (
    ANALYSIS_REQUEST_VALIDATOR, ARCHIVE_MAGIC, MAXIMUM_ARCHIVE_BYTES, MAXIMUM_FRAME_BYTES,
    ModelId, ProgressEvent, WORKER_EVENT_VALIDATOR,
)

logger = logging.getLogger("shrimply.sam2")
MIB = 1024**2
MODEL_PARAMETERS = {
    "facebook/sam2.1-hiera-tiny": 38_963_010,
    "facebook/sam2.1-hiera-small": 46_060_866,
    "facebook/sam2.1-hiera-base-plus": 80_850_690,
    "facebook/sam2.1-hiera-large": 224_447_154,
}


def profile(model_id: ModelId) -> resource.ResourceProfile:
    if env.INFERENCE_BACKEND == "native":
        # FP32 weights, positional grids and the peak Hiera workspace.
        return resource.ResourceProfile(resident_vram=MODEL_PARAMETERS[model_id] * 4 + 128 * MIB, active_vram=2048 * MIB)
    return resource.ResourceProfile(resident_vram=MODEL_PARAMETERS[model_id] * gpu.inference_dtype(gpu.device).itemsize, active_vram=512 * MIB)


async def handle_request(request: Request) -> Response:
    return await handle_archive_job(
        request, service="sam2", module="api.sam2.worker", operation="SAM2 analysis",
        content_type="application/x-shrimply-sam2-analysis", magic=ARCHIVE_MAGIC,
        max_header=MIB, max_frame=MAXIMUM_FRAME_BYTES, max_bytes=MAXIMUM_ARCHIVE_BYTES,
        label="SAM2", archive_label="SAM2 proxy", prefix="shrimply-sam2-", thread_name="sam2-request",
        req_validator=ANALYSIS_REQUEST_VALIDATOR, event_validator=WORKER_EVENT_VALIDATOR,
        profile_for=profile, make_progress=lambda msg, _s: ProgressEvent(message=msg, completed_frames=0, total_frames=1),
        job_logger=logger,
    )
