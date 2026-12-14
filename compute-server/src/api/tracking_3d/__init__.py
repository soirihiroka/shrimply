from collections.abc import Callable
from http import HTTPStatus
import logging

from fastapi import Request
from fastapi.responses import Response

from api import gpu, handle_upload_job, resource, respond_error
from api.media import scan_archive
from api.tracking_3d.protocol import (
    ANALYSIS_REQUEST_VALIDATOR, ARCHIVE_MAGIC, MAXIMUM_ARCHIVE_BYTES, MAXIMUM_HEADER_BYTES,
    MAXIMUM_JPEG_BYTES, AnalysisRequest, ModelId, ProgressEvent, WorkerEvent, WORKER_EVENT_VALIDATOR,
)

logger = logging.getLogger("shrimply.3dtracking")
server_logger = logging.getLogger("shrimply.server")
GIB = 1024**3
CONTENT_TYPE = "application/x-shrimply-3dtracking-analysis"
PROFILES = {
    "colmap/colmap": resource.ResourceProfile(active_vram=2 * GIB),
    "MIT-SPARK/VGGT-SLAM": resource.ResourceProfile(resident_vram=1_256_537_516 * 2, active_vram=4 * GIB),
}


def read_header(path: str, job: resource.ManagedJob) -> AnalysisRequest:
    return scan_archive(
        path, magic=ARCHIVE_MAGIC, max_header=MAXIMUM_HEADER_BYTES, max_frame=MAXIMUM_JPEG_BYTES,
        validator=ANALYSIS_REQUEST_VALIDATOR, label="3D tracking", indexed=True, check_cancelled=job.check_cancelled,
    )


def analyze(
    job: resource.ManagedJob, model_id: ModelId, path: str,
    send_event: Callable[[WorkerEvent | resource.QueuedEvent], None],
) -> None:
    resource.run_worker_job(
        job, resource.WorkerKey("3dtracking", model_id), PROFILES[model_id],
        "api.tracking_3d.worker", (model_id, gpu.device),
        name=f"3dtracking:{model_id}", label="3D tracking", model_id=model_id,
        payload_fn=path.encode, validator=WORKER_EVENT_VALIDATOR, wait_ready=False,
        make_progress=lambda msg, _s: ProgressEvent(message=msg, completed_frames=0, total_frames=1),
        send_event=send_event, job_logger=logger,
    )


def _read_and_check(path: str, job: resource.ManagedJob, _ctype: str, _size: int) -> AnalysisRequest | Response:
    req = read_header(path, job)
    if req.model == "MIT-SPARK/VGGT-SLAM" and not gpu.device.startswith("cuda:"):
        return respond_error(HTTPStatus.BAD_REQUEST, "unsupported_device", "MIT-SPARK/VGGT-SLAM requires a CUDA compute device")
    return req


async def handle_request(request: Request) -> Response:
    return await handle_upload_job(
        request, operation="3D tracking analysis", content_types=CONTENT_TYPE,
        max_bytes=MAXIMUM_ARCHIVE_BYTES, label="3D tracking request", max_label="8 GiB",
        prefix="shrimply-3dtracking-", temp_multiplier=2, read_header=_read_and_check,
        truncated_message="Truncated 3D tracking request body", thread_name="3dtracking-request",
        run_job=lambda job, req, path, _size, send: analyze(job, req.model, path, send),
        on_accepted=lambda client, job, req, size: server_logger.info(
            "Accepted 3D tracking request from %s job_id=%s model=%s with %d archive bytes", client, job.id, req.model, size
        ),
    )
