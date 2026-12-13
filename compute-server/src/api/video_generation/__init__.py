import logging
import os
from collections.abc import Callable
from dataclasses import replace
from multiprocessing.connection import Connection
from pathlib import Path

import msgspec

import env
from api import gpu, resource
from api.video_generation import resources as generation_resources
from api.video_generation.minimax_h3.inference import GenerationRequest as H3Request
from api.video_generation.protocol import (
    ErrorEvent,
    GenerationRequest,
    ModelId,
    OutputChunkEvent,
    OutputStartEvent,
    ProgressEvent,
    PublicEvent,
    ResultEvent,
    WORKER_EVENT_VALIDATOR,
    WorkerCheckpointEvent,
    WorkerEvent,
    WorkerResultEvent,
    WorkerStage,
)
from api.video_generation.requests import PreparedRequest, prepare_request
from api.video_generation.wan.inference import GenerationRequest as WanRequest

logger = logging.getLogger("shrimply.video_generation")
OUTPUT_CHUNK_BYTES = 1024 * 1024


def run_worker(
    connection: Connection,
    request: PreparedRequest,
    model_id: ModelId,
    device: str,
    stage: WorkerStage,
) -> None:
    from api.video_generation.worker import run

    run(connection, request, model_id, device, stage)


def start_worker(
    key: resource.WorkerKey,
    profile: resource.ResourceProfile,
    request: PreparedRequest,
    model_id: ModelId,
    stage: WorkerStage,
) -> resource.ManagedProcessWorker:
    worker = resource.ManagedProcessWorker.spawn(
        key,
        profile,
        run_worker,
        (request, model_id, gpu.device, stage),
        name=f"video-generation:{stage}:{model_id}",
        reusable=False,
        label="Video-generation",
    )
    logger.info(
        "Started video-generation worker pid=%s model=%s stage=%s",
        worker.pid,
        model_id,
        stage,
    )
    return worker


def _decode_event(payload: bytes) -> WorkerEvent:
    return WORKER_EVENT_VALIDATOR.validate_python(msgspec.msgpack.decode(payload))


def worker_key(model_id: ModelId, request: PreparedRequest) -> resource.WorkerKey:
    if isinstance(request, WanRequest):
        configuration = {
            "pipeline": "wan",
            "workflow": request.workflow,
        }
    else:
        configuration = {
            "adapter": request.lora or "",
            "adapter_scale": str(request.lora_scale),
            "adapter_weight": request.lora_weight_name or "",
            "attention": request.attention,
            "memory": request.memory,
            "pipeline": "minimax_h3",
            "quantization": "int8" if request.memory == "int8" else "bf16",
            "workflow": request.workflow,
        }
    return resource.WorkerKey(
        "video_generation", model_id, tuple(sorted(configuration.items()))
    )


def with_transient_output(
    request: PreparedRequest, job_id: str
) -> tuple[PreparedRequest, Path, Path]:
    final_output = request.output
    transient = final_output.with_name(
        f".{final_output.stem}.{job_id}{final_output.suffix}"
    )
    if isinstance(request, H3Request):
        return replace(request, output=transient), final_output, transient
    return request.model_copy(update={"output": transient}), final_output, transient


def remove_transient_output(path: Path) -> None:
    path.unlink(missing_ok=True)
    path.with_name(path.name + ".tmp").unlink(missing_ok=True)
    path.with_name(f".{path.stem}.partial{path.suffix}").unlink(missing_ok=True)


def stream_output(
    job: resource.ManagedJob,
    path: Path,
    send_event: Callable[[PublicEvent | resource.QueuedEvent], None],
) -> None:
    size = path.stat().st_size
    if size <= 0:
        raise RuntimeError("Video generation produced an empty output")
    send_event(OutputStartEvent(bytes=size))
    with path.open("rb") as output:
        while chunk := output.read(OUTPUT_CHUNK_BYTES):
            job.check_cancelled()
            send_event(OutputChunkEvent(data=chunk))


def generate(
    job: resource.ManagedJob,
    request: GenerationRequest,
    send_event: Callable[[PublicEvent | resource.QueuedEvent], None],
) -> None:
    if not gpu.device.startswith("cuda:"):
        raise RuntimeError("Video generation requires a selected CUDA device")
    prepared = prepare_request(request)
    request.inputs.clear()
    prepared, final_output, transient_output = with_transient_output(prepared, job.id)
    profile = generation_resources.profile(prepared)
    key = worker_key(request.model, prepared)
    env.configure_video_generation_worker()
    stage: WorkerStage = "generation"
    committed = False

    def attempt(
        lease: resource.WorkerLease,
        worker: resource.ManagedProcessWorker,
        can_retry_oom: bool,
    ) -> bool:
        nonlocal stage, committed
        lease.set_state("loading")
        send_event(
            ProgressEvent(
                message=(
                    "Starting video-generation worker…"
                    if stage == "generation"
                    else "Starting isolated MiniMax H3 decode worker…"
                ),
                model=request.model,
                state="loading",
            )
        )
        while True:
            event = worker.receive(
                job,
                _decode_event,
                exit_error=lambda: EOFError(
                    "Video-generation worker exited without a result"
                ),
            )
            match event:
                case ProgressEvent():
                    state: resource.WorkerState = (
                        "loading"
                        if event.state == "loading"
                        else "decoding"
                        if event.state == "decoding"
                        else "streaming"
                        if event.state == "streaming"
                        else "running"
                    )
                    lease.set_state(state)
                    send_event(event)
                case WorkerCheckpointEvent():
                    job.check_cancelled()
                    stage = "decode"
                    pid = worker.replace_process(
                        run_worker,
                        (prepared, request.model, gpu.device, stage),
                        name=f"video-generation:{stage}:{request.model}",
                    )
                    logger.info(
                        "Started video-generation worker pid=%s model=%s stage=%s",
                        pid,
                        request.model,
                        stage,
                    )
                    lease.set_state("loading")
                    send_event(
                        ProgressEvent(
                            message="Starting isolated MiniMax H3 decode worker…",
                            model=request.model,
                            state="loading",
                        )
                    )
                case WorkerResultEvent():
                    job.check_cancelled()
                    output = Path(event.output)
                    if output != transient_output:
                        raise RuntimeError("Worker returned an unexpected output path")
                    os.replace(transient_output, final_output)
                    committed = True
                    lease.set_state("streaming")
                    send_event(
                        ProgressEvent(
                            message="Transferring generated video…",
                            model=request.model,
                            state="streaming",
                        )
                    )
                    stream_output(job, final_output, send_event)
                    lease.complete()
                    send_event(ResultEvent(result=event.result))
                    return False
                case ErrorEvent():
                    if can_retry_oom and gpu.is_out_of_memory(event.message):
                        return True
                    send_event(event)
                    return False

    try:
        resource.run_managed_job(
            job,
            key,
            profile,
            lambda: start_worker(key, profile, prepared, request.model, stage),
            send_event,
            attempt,
            retry_progress=lambda: ProgressEvent(
                message="Retrying after freeing GPU memory…",
                model=request.model,
                state="loading",
            ),
        )
    finally:
        if not committed:
            remove_transient_output(transient_output)
