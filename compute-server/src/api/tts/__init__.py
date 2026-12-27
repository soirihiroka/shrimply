from collections.abc import Callable
import logging
from typing import cast

from fastapi import Request
from fastapi.responses import Response

import env
from api import gpu, handle_msgpack_job, resource
from api.tts.memory import index_profile, qwen_profile
from api.tts.protocol import ProgressEvent, WORKER_EVENT_VALIDATOR, WorkerEvent, WorkerState
from api.tts.requests import IndexTts2Request, OpenYukkuriRequest, SPEECH_JOB_VALIDATOR, SpeechJob

logger = logging.getLogger("shrimply.tts")
server_logger = logging.getLogger("shrimply.server")


def synthesize(
    speech: SpeechJob, job: resource.ManagedJob,
    send_event: Callable[[WorkerEvent | resource.QueuedEvent], None],
) -> None:
    request, precision = speech.request, speech.precision
    worker = "api.tts.worker"
    worker_cfg: tuple[tuple[str, str], ...] = ()
    if isinstance(request, OpenYukkuriRequest):
        profile = resource.ResourceProfile(resident_ram=64 * 1024**2, active_ram=64 * 1024**2)
    else:
        dtype = gpu.inference_dtype(gpu.device, precision)
        worker_cfg = (("precision", precision),)
        native = env.INFERENCE_BACKEND == "native"
        if native:
            worker_cfg += (("backend", env.INFERENCE_BACKEND),)
        if isinstance(request, IndexTts2Request):
            if native:
                if not gpu.device.startswith("cuda:"):
                    raise ValueError("Native IndexTTS requires CUDA")
                worker = "api.tts.index_tts.native"
            profile = index_profile(request, dtype, native)
        else:
            profile = qwen_profile(request.model, dtype, native)
    resource.run_worker_job(
        job, resource.WorkerKey("tts", request.model, worker_cfg),
        profile,
        worker, (request.model, gpu.device, precision),
        name=f"tts:{request.model}", label="Text-to-speech", model_id=request.model,
        payload_fn=lambda: speech, validator=WORKER_EVENT_VALIDATOR,
        make_progress=lambda msg, state: ProgressEvent(message=msg, model=request.model, state=cast(WorkerState, state)),
        send_event=send_event, job_logger=logger,
    )


async def handle_request(request: Request) -> Response:
    return await handle_msgpack_job(
        request, operation="text-to-speech", max_bytes=65 * 1024 * 1024,
        label="Speech request", max_label="65 MiB", validator=SPEECH_JOB_VALIDATOR,
        thread_name="tts-request", run_job=synthesize,
        on_accepted=lambda client, speech: server_logger.info(
            "Accepted text-to-speech request from %s model=%s text_length=%d", client, speech.request.model, len(speech.request.text)
        ),
    )
