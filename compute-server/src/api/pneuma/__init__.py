import logging
from collections.abc import Callable
from typing import cast

from api import gpu, resource
from api.pneuma import resources as pneuma_resources
from api.pneuma.catalog import MODEL_DIRECTORY
from api.pneuma.protocol import (
    ConversionRequest,
    ProgressEvent,
    WORKER_EVENT_VALIDATOR,
    WorkerEvent,
    WorkerState,
)
from api.protocol import decode_event, encode_event

logger = logging.getLogger("shrimply.pneuma")


def convert(
    request: ConversionRequest,
    job: resource.ManagedJob,
    send_event: Callable[[WorkerEvent | resource.QueuedEvent], None],
) -> None:
    payload = encode_event(request)
    loading_model = False
    processing = False

    def on_progress(
        lease: resource.WorkerLease, event: ProgressEvent, sent: bool
    ) -> bool:
        nonlocal loading_model, processing
        loading_model = loading_model or event.state == "loading"
        if (
            sent
            and not processing
            and event.state == "converting"
            and (
                request.model == "none"
                or (loading_model and event.message.startswith("Extracted F0 with "))
            )
        ):
            lease.set_state("running")
            processing = True
        return sent

    resource.run_ready_worker_job(
        job,
        resource.WorkerKey("pneuma", request.model),
        pneuma_resources.request(request.model, MODEL_DIRECTORY),
        "api.pneuma.worker",
        (gpu.device,),
        name=f"pneuma:{request.model}",
        label="Pneuma",
        model_id=request.model,
        payload_fn=lambda: payload,
        decode=lambda data: decode_event(WORKER_EVENT_VALIDATOR, data),
        make_progress=lambda msg, state: ProgressEvent(
            message=msg, model=request.model, state=cast(WorkerState, state)
        ),
        send_event=send_event,
        job_logger=logger,
        on_progress=on_progress,
    )
