import logging
from collections.abc import Callable
from multiprocessing.connection import Connection

import msgspec

from api import gpu, resource
from api.tts import resources as tts_resources
from api.tts.protocol import (
    ErrorEvent,
    ModelId,
    Precision,
    ProgressEvent,
    ResultEvent,
    SynthesisRequest,
    WORKER_EVENT_VALIDATOR,
    WorkerEvent,
)
from api.tts.requests import request_precision

logger = logging.getLogger("shrimply.tts")


def run_worker(
    connection: Connection, model_id: ModelId, device: str, precision: Precision
) -> None:
    from api.tts.worker import run

    run(connection, model_id, device, precision)


def start_worker(
    key: resource.WorkerKey,
    profile: resource.ResourceProfile,
    model_id: ModelId,
    precision: Precision,
) -> resource.ManagedProcessWorker:
    worker = resource.ManagedProcessWorker.spawn(
        key,
        profile,
        run_worker,
        (model_id, gpu.device, precision),
        name=f"tts:{model_id}",
        label="text-to-speech",
        stop_logger=logger,
    )
    logger.info(
        "Started text-to-speech worker pid=%s model=%s precision=%s",
        worker.pid,
        model_id,
        precision,
    )
    return worker


def _decode_event(payload: bytes) -> WorkerEvent:
    return WORKER_EVENT_VALIDATOR.validate_python(msgspec.msgpack.decode(payload))


def synthesize(
    request: SynthesisRequest,
    job: resource.ManagedJob,
    send_event: Callable[[WorkerEvent | resource.QueuedEvent], None],
) -> None:
    precision = request_precision(request)
    key = resource.WorkerKey("tts", request.model, (("precision", precision),))
    dtype = gpu.inference_dtype(gpu.device, precision)
    profile = tts_resources.request(
        request.model,
        dtype,
        gpu.device.startswith("cuda:"),
    )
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
        if not starting:
            job.check_cancelled()
            worker.send_bytes(payload)
            lease.set_state("running")
            sent_request = True
        while True:
            event = worker.receive(
                job,
                _decode_event,
                exit_error=lambda: RuntimeError(
                    "Text-to-speech worker stopped unexpectedly"
                ),
            )
            match event:
                case ProgressEvent():
                    send_event(event)
                    logger.info(
                        "Text-to-speech worker pid=%s model=%s: %s",
                        worker.pid,
                        request.model,
                        event.message,
                    )
                    if event.state == "ready" and not sent_request:
                        job.check_cancelled()
                        worker.send_bytes(payload)
                        lease.set_state("running")
                        sent_request = True
                case ResultEvent():
                    lease.complete()
                    send_event(event)
                    logger.info(
                        "Text-to-speech worker pid=%s model=%s completed request",
                        worker.pid,
                        request.model,
                    )
                    return False
                case ErrorEvent():
                    if can_retry_oom and gpu.is_out_of_memory(event.message):
                        return True
                    send_event(event)
                    logger.error(
                        "Text-to-speech worker pid=%s model=%s failed code=%s",
                        worker.pid,
                        request.model,
                        event.code,
                    )
                    return False

    resource.run_managed_job(
        job,
        key,
        profile,
        lambda: start_worker(key, profile, request.model, precision),
        send_event,
        attempt,
        retry_progress=lambda: ProgressEvent(
            message="Retrying after freeing GPU memory...",
            model=request.model,
            state="loading",
        ),
    )
