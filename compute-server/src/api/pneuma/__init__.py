import logging
from collections.abc import Callable
from multiprocessing.connection import Connection

import msgspec

from api import gpu, resource
from api.pneuma import resources as pneuma_resources
from api.pneuma.catalog import MODEL_DIRECTORY
from api.pneuma.protocol import (
    ConversionRequest,
    ErrorEvent,
    ProgressEvent,
    ResultEvent,
    WORKER_EVENT_VALIDATOR,
    WorkerEvent,
)

logger = logging.getLogger("shrimply.pneuma")


def run_worker(connection: Connection, device: str) -> None:
    from api.pneuma.worker import run

    run(connection, device)


def start_worker(
    key: resource.WorkerKey, profile: resource.ResourceProfile
) -> resource.ManagedProcessWorker:
    worker = resource.ManagedProcessWorker.spawn(
        key,
        profile,
        run_worker,
        (gpu.device,),
        name=f"pneuma:{key.model}",
        label="Pneuma",
        stop_logger=logger,
    )
    logger.info("Started Pneuma worker pid=%s model=%s", worker.pid, key.model)
    return worker


def _decode_event(payload: bytes) -> WorkerEvent:
    return WORKER_EVENT_VALIDATOR.validate_python(msgspec.msgpack.decode(payload))


def convert(
    request: ConversionRequest,
    job: resource.ManagedJob,
    send_event: Callable[[WorkerEvent | resource.QueuedEvent], None],
) -> None:
    key = resource.WorkerKey("pneuma", request.model)
    profile = pneuma_resources.request(request.model, MODEL_DIRECTORY)
    payload = msgspec.msgpack.encode(request.model_dump(mode="python"))

    def attempt(
        lease: resource.WorkerLease,
        worker: resource.ManagedProcessWorker,
        can_retry_oom: bool,
    ) -> bool:
        starting = worker.state == "loading"
        send_event(
            ProgressEvent(
                message="Starting worker..." if starting else "Worker ready",
                model=request.model,
                state="loading" if starting else "ready",
            )
        )
        sent_request = False
        loading_model = False
        processing = False
        if not starting:
            job.check_cancelled()
            worker.send_bytes(payload)
            sent_request = True
        while True:
            event = worker.receive(job, _decode_event)
            match event:
                case ProgressEvent():
                    send_event(event)
                    loading_model = loading_model or event.state == "loading"
                    if event.state == "ready" and not sent_request:
                        job.check_cancelled()
                        worker.send_bytes(payload)
                        sent_request = True
                    elif (
                        sent_request
                        and not processing
                        and event.state == "converting"
                        and (
                            request.model == "none"
                            or loading_model
                            and event.message.startswith("Extracted F0 with ")
                        )
                    ):
                        lease.set_state("running")
                        processing = True
                case ResultEvent():
                    lease.complete()
                    send_event(event)
                    logger.info(
                        "Pneuma worker pid=%s model=%s completed request",
                        worker.pid,
                        request.model,
                    )
                    return False
                case ErrorEvent():
                    if can_retry_oom and gpu.is_out_of_memory(event.message):
                        return True
                    send_event(event)
                    logger.error(
                        "Pneuma worker pid=%s model=%s failed: %s: %s",
                        worker.pid,
                        request.model,
                        event.code,
                        event.message,
                    )
                    return False

    resource.run_managed_job(
        job,
        key,
        profile,
        lambda: start_worker(key, profile),
        send_event,
        attempt,
        retry_progress=lambda: ProgressEvent(
            message="Retrying after freeing GPU memory...",
            model=request.model,
            state="loading",
        ),
    )
