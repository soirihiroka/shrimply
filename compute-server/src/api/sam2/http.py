import logging
import os

from fastapi import Request
from fastapi.responses import Response

from api import handle_archive_job, resource, sam2
from api.media import read_archive_header
from api.sam2.protocol import (
    ANALYSIS_REQUEST_VALIDATOR,
    ARCHIVE_MAGIC,
    MAXIMUM_ARCHIVE_BYTES,
    MAXIMUM_FRAME_BYTES,
    AnalysisRequest,
    ErrorEvent,
)

logger = logging.getLogger("shrimply.server")
CONTENT_TYPE = "application/x-shrimply-sam2-analysis"
MAXIMUM_HEADER_BYTES = 1024 * 1024


def read_header(path: str, job: resource.ManagedJob) -> AnalysisRequest:
    with open(path, "rb") as file:
        request = read_archive_header(
            file,
            magic=ARCHIVE_MAGIC,
            max_header=MAXIMUM_HEADER_BYTES,
            validator=ANALYSIS_REQUEST_VALIDATOR,
            label="SAM2 proxy",
        )
        size = os.path.getsize(path)
        for _ in range(request.frame_count):
            job.check_cancelled()
            length_bytes = file.read(8)
            if len(length_bytes) != 8:
                raise ValueError("Truncated SAM2 proxy archive")
            length = int.from_bytes(length_bytes, "little")
            if not 0 < length <= MAXIMUM_FRAME_BYTES:
                raise ValueError("Invalid SAM2 proxy frame length")
            if length > size - file.tell():
                raise ValueError("Truncated SAM2 proxy archive")
            file.seek(length, 1)
        if file.tell() != size:
            raise ValueError("Unexpected trailing SAM2 proxy archive data")
        return request


async def handle_request(request: Request) -> Response:
    return await handle_archive_job(
        request,
        operation="SAM2 analysis",
        content_type=CONTENT_TYPE,
        max_bytes=MAXIMUM_ARCHIVE_BYTES,
        label="SAM2 request",
        max_label="8 GiB",
        prefix="shrimply-sam2-",
        read_header=read_header,
        error_type=ErrorEvent,
        thread_name="sam2-request",
        run_job=lambda job, req, path, send: sam2.analyze(job, req.model, path, send),
        on_accepted=lambda client, _job, req, size: logger.info(
            "Accepted SAM2 request from %s model=%s with %d archive bytes",
            client,
            req.model,
            size,
        ),
    )
