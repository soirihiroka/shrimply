import logging
from collections.abc import Callable

from api import resource
from api.sam2 import resources as sam2_resources
from api.sam2.protocol import ModelId, ProgressEvent, WorkerEvent, decode_event

logger = logging.getLogger("shrimply.sam2")


def analyze(
    job: resource.ManagedJob,
    model_id: ModelId,
    path: str,
    send_event: Callable[[WorkerEvent | resource.QueuedEvent], None],
) -> None:
    resource.run_archive_worker_job(
        job,
        resource.WorkerKey("sam2", model_id),
        sam2_resources.profile(model_id),
        "api.sam2.worker",
        model_id,
        path,
        name=f"sam2:{model_id}",
        label="SAM2",
        decode=decode_event,
        make_progress=lambda msg: ProgressEvent(
            message=msg, completed_frames=0, total_frames=1
        ),
        send_event=send_event,
        job_logger=logger,
    )
