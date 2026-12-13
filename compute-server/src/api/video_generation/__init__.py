from collections.abc import Callable
from dataclasses import replace
import logging
import os
from pathlib import Path

import env

from api import gpu, resource
from api.protocol import decode_event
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
_STATE_MAP: dict[str, resource.WorkerState] = {"loading": "loading", "decoding": "decoding", "streaming": "streaming"}


def worker_key(model_id: ModelId, request: PreparedRequest) -> resource.WorkerKey:
    if isinstance(request, WanRequest):
        cfg = {"pipeline": "wan", "workflow": request.workflow}
    else:
        cfg = {
            "adapter": request.lora or "", "adapter_scale": str(request.lora_scale),
            "adapter_weight": request.lora_weight_name or "", "attention": request.attention,
            "memory": request.memory, "pipeline": "minimax_h3",
            "quantization": "int8" if request.memory == "int8" else "bf16", "workflow": request.workflow,
        }
    return resource.WorkerKey("video_generation", model_id, tuple(sorted(cfg.items())))


def remove_transient_output(path: Path) -> None:
    for p in (path, path.with_name(path.name + ".tmp"), path.with_name(f".{path.stem}.partial{path.suffix}")):
        p.unlink(missing_ok=True)


def generate(
    job: resource.ManagedJob, request: GenerationRequest, send_event: Callable[[PublicEvent | resource.QueuedEvent], None]
) -> None:
    if not gpu.device.startswith("cuda:"):
        raise RuntimeError("Video generation requires a selected CUDA device")
    prepared = prepare_request(request)
    request.inputs.clear()
    final_output = prepared.output
    transient = final_output.with_name(f".{final_output.stem}.{job.id}{final_output.suffix}")
    prepared = replace(prepared, output=transient) if isinstance(prepared, H3Request) else prepared.model_copy(update={"output": transient})
    profile, key = generation_resources.profile(prepared), worker_key(request.model, prepared)
    env.configure_video_generation_worker()
    stage: WorkerStage = "generation"
    committed = False

    def spawn() -> resource.ManagedProcessWorker:
        worker = resource.ManagedProcessWorker.spawn_module(
            key, profile, "api.video_generation.worker", (prepared, request.model, gpu.device, stage),
            name=f"video-generation:{stage}:{request.model}", reusable=False, label="Video-generation",
        )
        logger.info("Started video-generation worker pid=%s model=%s stage=%s", worker.pid, request.model, stage)
        return worker

    def attempt(lease: resource.WorkerLease, worker: resource.ManagedProcessWorker, can_retry_oom: bool) -> bool:
        nonlocal stage, committed
        lease.set_state("loading")
        send_event(ProgressEvent(
            message="Starting video-generation worker…" if stage == "generation" else "Starting isolated MiniMax H3 decode worker…",
            model=request.model, state="loading",
        ))
        while True:
            event: WorkerEvent = worker.receive(
                job, lambda payload: decode_event(WORKER_EVENT_VALIDATOR, payload),
                exit_error=lambda: EOFError("Video-generation worker exited without a result"),
            )
            match event:
                case ProgressEvent():
                    lease.set_state(_STATE_MAP.get(event.state, "running"))
                    send_event(event)
                case WorkerCheckpointEvent():
                    job.check_cancelled()
                    stage = "decode"
                    pid = worker.replace_process(
                        resource.run_module_worker,
                        ("api.video_generation.worker", prepared, request.model, gpu.device, stage),
                        name=f"video-generation:{stage}:{request.model}",
                    )
                    logger.info("Started video-generation worker pid=%s model=%s stage=%s", pid, request.model, stage)
                    lease.set_state("loading")
                    send_event(ProgressEvent(message="Starting isolated MiniMax H3 decode worker…", model=request.model, state="loading"))
                case WorkerResultEvent():
                    job.check_cancelled()
                    if Path(event.output) != transient:
                        raise RuntimeError("Worker returned an unexpected output path")
                    os.replace(transient, final_output)
                    committed = True
                    lease.set_state("streaming")
                    send_event(ProgressEvent(message="Transferring generated video…", model=request.model, state="streaming"))
                    size = final_output.stat().st_size
                    if size <= 0:
                        raise RuntimeError("Video generation produced an empty output")
                    send_event(OutputStartEvent(bytes=size))
                    with final_output.open("rb") as out:
                        while chunk := out.read(OUTPUT_CHUNK_BYTES):
                            job.check_cancelled()
                            send_event(OutputChunkEvent(data=chunk))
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
            job, key, profile, spawn, send_event, attempt,
            retry_progress=lambda: ProgressEvent(message="Retrying after freeing GPU memory…", model=request.model, state="loading"),
        )
    finally:
        if not committed:
            remove_transient_output(transient)
