import logging
from collections.abc import Callable

from api import gpu, resource
from api.tracking_3d import resources as tracking_resources
from api.tracking_3d.protocol import ModelId, ProgressEvent, WorkerEvent, decode_event

logger = logging.getLogger("shrimply.3dtracking")


def cuda_selected() -> bool:
    return gpu.device.startswith("cuda:")


def analyze(
    job: resource.ManagedJob,
    model_id: ModelId,
    path: str,
    send_event: Callable[[WorkerEvent | resource.QueuedEvent], None],
) -> None:
    resource.run_archive_worker_job(
        job,
        resource.WorkerKey("3dtracking", model_id),
        tracking_resources.profile(model_id),
        "api.tracking_3d.worker",
        model_id,
        path,
        name=f"3dtracking:{model_id}",
        label="3D tracking",
        decode=decode_event,
        make_progress=lambda msg: ProgressEvent(
            message=msg, completed_frames=0, total_frames=1
        ),
        send_event=send_event,
        job_logger=logger,
    )
