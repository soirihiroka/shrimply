import logging
import os
from http import HTTPStatus

from fastapi import Request
from fastapi.responses import Response

from api import handle_archive_job, resource, respond_error, tracking_3d
from api.media import read_archive_header
from api.tracking_3d.protocol import (
    ANALYSIS_REQUEST_VALIDATOR,
    ARCHIVE_MAGIC,
    MAXIMUM_ARCHIVE_BYTES,
    MAXIMUM_HEADER_BYTES,
    MAXIMUM_JPEG_BYTES,
    AnalysisRequest,
    ErrorEvent,
)

logger = logging.getLogger("shrimply.server")
CONTENT_TYPE = "application/x-shrimply-3dtracking-analysis"


def read_header(path: str, job: resource.ManagedJob) -> AnalysisRequest:
    with open(path, "rb") as file:
        request = read_archive_header(
            file,
            magic=ARCHIVE_MAGIC,
            max_header=MAXIMUM_HEADER_BYTES,
            validator=ANALYSIS_REQUEST_VALIDATOR,
            label="3D tracking",
        )
        size = os.path.getsize(path)
        seen: set[int] = set()
        for _ in range(request.frame_count):
            job.check_cancelled()
            record = file.read(16)
            if len(record) != 16:
                raise ValueError("Truncated 3D tracking archive")
            frame_index = int.from_bytes(record[:8], "little")
            length = int.from_bytes(record[8:], "little")
            if frame_index >= request.frame_count or frame_index in seen:
                raise ValueError("Invalid or duplicate 3D tracking frame index")
            if length > MAXIMUM_JPEG_BYTES or length > size - file.tell():
                raise ValueError("Invalid 3D tracking JPEG length")
            seen.add(frame_index)
            file.seek(length, 1)
        if file.tell() != size:
            raise ValueError("Unexpected trailing 3D tracking archive data")
        return request


def _check_device(req: AnalysisRequest) -> Response | None:
    if req.model == "MIT-SPARK/VGGT-SLAM" and not tracking_3d.cuda_selected():
        return respond_error(
            HTTPStatus.BAD_REQUEST,
            "unsupported_device",
            "MIT-SPARK/VGGT-SLAM requires a CUDA compute device",
        )
    return None


async def handle_request(request: Request) -> Response:
    return await handle_archive_job(
        request,
        operation="3D tracking analysis",
        content_type=CONTENT_TYPE,
        max_bytes=MAXIMUM_ARCHIVE_BYTES,
        label="3D tracking request",
        max_label="8 GiB",
        prefix="shrimply-3dtracking-",
        temp_multiplier=2,
        read_header=read_header,
        error_type=ErrorEvent,
        thread_name="3dtracking-request",
        run_job=lambda job, req, path, send: tracking_3d.analyze(
            job, req.model, path, send
        ),
        post_header_check=_check_device,
        on_accepted=lambda client, job, req, size: logger.info(
            "Accepted 3D tracking request from %s job_id=%s model=%s with %d archive bytes",
            client,
            job.id,
            req.model,
            size,
        ),
    )
