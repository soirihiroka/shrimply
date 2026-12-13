import logging
from collections.abc import Callable
from typing import cast

from api import gpu, resource
from api.protocol import decode_event, encode_event
from api.tts import resources as tts_resources
from api.tts.protocol import (
    ProgressEvent,
    SynthesisRequest,
    WORKER_EVENT_VALIDATOR,
    WorkerEvent,
    WorkerState,
)
from api.tts.requests import request_precision

logger = logging.getLogger("shrimply.tts")


def synthesize(
    request: SynthesisRequest,
    job: resource.ManagedJob,
    send_event: Callable[[WorkerEvent | resource.QueuedEvent], None],
) -> None:
    precision = request_precision(request)
    dtype = gpu.inference_dtype(gpu.device, precision)
    payload = encode_event(request)
    resource.run_ready_worker_job(
        job,
        resource.WorkerKey("tts", request.model, (("precision", precision),)),
        tts_resources.request(request.model, dtype, gpu.device.startswith("cuda:")),
        "api.tts.worker",
        (request.model, gpu.device, precision),
        name=f"tts:{request.model}",
        label="Text-to-speech",
        model_id=request.model,
        payload_fn=lambda: payload,
        decode=lambda data: decode_event(WORKER_EVENT_VALIDATOR, data),
        make_progress=lambda msg, state: ProgressEvent(
            message=msg, model=request.model, state=cast(WorkerState, state)
        ),
        send_event=send_event,
        job_logger=logger,
    )
