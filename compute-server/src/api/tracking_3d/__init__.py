import logging
from collections.abc import Callable
from multiprocessing.connection import Connection

from api import gpu, resource
from api.tracking_3d import resources as tracking_resources
from api.tracking_3d.protocol import (
    CameraEvent,
    ErrorEvent,
    ModelId,
    ProgressEvent,
    ResultEvent,
    WorkerEvent,
    decode_event,
)

logger = logging.getLogger("shrimply.3dtracking")


def cuda_selected() -> bool:
    return gpu.device.startswith("cuda:")


def run_worker(connection: Connection, model_id: ModelId, device: str) -> None:
    from api.tracking_3d.worker import run

    run(connection, model_id, device)


def start_worker(
    key: resource.WorkerKey, profile: resource.ResourceProfile, model_id: ModelId
) -> resource.ManagedProcessWorker:
    worker = resource.ManagedProcessWorker.spawn(
        key,
        profile,
        run_worker,
        (model_id, gpu.device),
        name=f"3dtracking:{model_id}",
        label="3D tracking",
    )
    logger.info("Started 3D tracking worker pid=%s model=%s", worker.pid, model_id)
    return worker


def analyze(
    job: resource.ManagedJob,
    model_id: ModelId,
    path: str,
    send_event: Callable[[WorkerEvent | resource.QueuedEvent], None],
) -> None:
    key = resource.WorkerKey("3dtracking", model_id)
    profile = tracking_resources.profile(model_id)

    def attempt(
        lease: resource.WorkerLease,
        worker: resource.ManagedProcessWorker,
        can_retry_oom: bool,
    ) -> bool:
        loading = worker.state == "loading"
        lease.set_state("loading" if loading else "running")
        send_event(
            ProgressEvent(
                message=(
                    f"Loading {model_id}..."
                    if loading
                    else "Analyzing with loaded 3D tracking model..."
                ),
                completed_frames=0,
                total_frames=1,
            )
        )
        worker.send_bytes(path.encode())
        while True:
            event = worker.receive(
                job,
                decode_event,
                exit_error=lambda: EOFError(
                    "3D tracking worker exited without a result"
                ),
            )
            match event:
                case ProgressEvent():
                    lease.set_state(
                        "loading"
                        if event.message.startswith("Loading ")
                        else "running"
                    )
                    send_event(event)
                case CameraEvent():
                    lease.set_state("running")
                    send_event(event)
                case ResultEvent():
                    lease.complete()
                    send_event(event)
                    return False
                case ErrorEvent():
                    if can_retry_oom and gpu.is_out_of_memory(event.message):
                        return True
                    send_event(event)
                    return False

    resource.run_managed_job(
        job,
        key,
        profile,
        lambda: start_worker(key, profile, model_id),
        send_event,
        attempt,
        retry_progress=lambda: ProgressEvent(
            message="Retrying after freeing GPU memory...",
            completed_frames=0,
            total_frames=1,
        ),
    )
