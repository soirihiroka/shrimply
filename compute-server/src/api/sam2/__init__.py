from collections.abc import Callable
import logging

from fastapi import Request
from fastapi.responses import Response

from api import gpu, handle_upload_job, resource
from api.media import scan_archive
from api.sam2.protocol import (
    ANALYSIS_REQUEST_VALIDATOR, ARCHIVE_MAGIC, MAXIMUM_ARCHIVE_BYTES, MAXIMUM_FRAME_BYTES,
    AnalysisRequest, ModelId, ProgressEvent, WorkerEvent, WORKER_EVENT_VALIDATOR,
)

logger = logging.getLogger("shrimply.sam2")
server_logger = logging.getLogger("shrimply.server")
MIB = 1024**2
CONTENT_TYPE = "application/x-shrimply-sam2-analysis"
MAXIMUM_HEADER_BYTES = MIB
MODEL_PARAMETERS = {
    "facebook/sam2.1-hiera-tiny": 38_963_010,
    "facebook/sam2.1-hiera-small": 46_060_866,
    "facebook/sam2.1-hiera-base-plus": 80_850_690,
    "facebook/sam2.1-hiera-large": 224_447_154,
}


def profile(model_id: ModelId) -> resource.ResourceProfile:
    weight_bytes = MODEL_PARAMETERS[model_id] * gpu.inference_dtype(gpu.device).itemsize
    return resource.ResourceProfile(resident_vram=weight_bytes, active_vram=512 * MIB)


def read_header(path: str, job: resource.ManagedJob) -> AnalysisRequest:
    return scan_archive(
        path, magic=ARCHIVE_MAGIC, max_header=MAXIMUM_HEADER_BYTES, max_frame=MAXIMUM_FRAME_BYTES,
        validator=ANALYSIS_REQUEST_VALIDATOR, label="SAM2 proxy", check_cancelled=job.check_cancelled,
    )


def analyze(
    job: resource.ManagedJob, model_id: ModelId, path: str,
    send_event: Callable[[WorkerEvent | resource.QueuedEvent], None],
) -> None:
    resource.run_worker_job(
        job, resource.WorkerKey("sam2", model_id), profile(model_id),
        "api.sam2.worker", (model_id, gpu.device),
        name=f"sam2:{model_id}", label="SAM2", model_id=model_id,
        payload_fn=path.encode, validator=WORKER_EVENT_VALIDATOR, wait_ready=False,
        make_progress=lambda msg, _s: ProgressEvent(message=msg, completed_frames=0, total_frames=1),
        send_event=send_event, job_logger=logger,
    )


async def handle_request(request: Request) -> Response:
    return await handle_upload_job(
        request, operation="SAM2 analysis", content_types=CONTENT_TYPE,
        max_bytes=MAXIMUM_ARCHIVE_BYTES, label="SAM2 request", max_label="8 GiB",
        prefix="shrimply-sam2-", read_header=lambda path, job, _c, _s: read_header(path, job),
        truncated_message="Truncated SAM2 request body", thread_name="sam2-request",
        run_job=lambda job, req, path, _size, send: analyze(job, req.model, path, send),
        on_accepted=lambda client, _job, req, size: server_logger.info(
            "Accepted SAM2 request from %s model=%s with %d archive bytes", client, req.model, size
        ),
    )
