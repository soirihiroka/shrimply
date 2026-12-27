from collections.abc import Callable
from dataclasses import replace
from http import HTTPStatus
import logging
import os
from pathlib import Path

from fastapi import Request
from fastapi.responses import Response

from api import gpu, handle_msgpack_job, resource, respond_error
from api.video_generation.minimax_h3.inference import GenerationRequest as H3Request
from api.video_generation.protocol import (
    ErrorEvent, GENERATION_REQUEST_VALIDATOR, GenerationRequest, ModelId,
    OutputChunkEvent, OutputStartEvent, ProgressEvent, PublicEvent, ResultEvent,
    WORKER_EVENT_VALIDATOR, WorkerCheckpointEvent, WorkerEvent, WorkerResultEvent, WorkerStage,
)
from api.video_generation.requests import PreparedRequest, prepare_request, validate_inputs
from api.video_generation.wan.inference import (
    WAN21_MODEL_ID, WAN22_MODEL_ID, GenerationRequest as WanRequest,
)

logger = logging.getLogger("shrimply.video_generation")
server_logger = logging.getLogger("shrimply.server")
GIB = 1024**3
OUTPUT_CHUNK_BYTES = 1024 * 1024
_STATE_MAP: dict[str, resource.WorkerState] = {"loading": "loading", "decoding": "decoding", "streaming": "streaming"}
_WAN_PROFILES = {
    WAN21_MODEL_ID: resource.ResourceProfile(20 * GIB, 3 * GIB, 4 * GIB, 7 * GIB),
    WAN22_MODEL_ID: resource.ResourceProfile(24 * GIB, 10 * GIB, 8 * GIB, 14 * GIB),
}
_H3_PROFILES = {
    "bf16": resource.ResourceProfile(120 * GIB, 50 * GIB, 20 * GIB, 20 * GIB),
    "stream": resource.ResourceProfile(120 * GIB, 18 * GIB, 20 * GIB, 6 * GIB),
    "int8": resource.ResourceProfile(64 * GIB, 36 * GIB, 16 * GIB, 12 * GIB),
    "auto": resource.ResourceProfile(0, 50 * GIB, 0, 20 * GIB),
    "hybrid": resource.ResourceProfile(0, 50 * GIB, 0, 20 * GIB),
}


def _profile(prepared: PreparedRequest) -> resource.ResourceProfile:
    table = _WAN_PROFILES if isinstance(prepared, WanRequest) else _H3_PROFILES
    key = prepared.model if isinstance(prepared, WanRequest) else prepared.memory
    if key not in table:
        raise ValueError(f"Unknown video-generation profile key: {key}")
    return table[key]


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
    job: resource.ManagedJob, request: GenerationRequest, send_event: Callable[[PublicEvent], None]
) -> None:
    if not gpu.device.startswith("cuda:"):
        raise RuntimeError("Video generation requires a selected CUDA device")
    prepared = prepare_request(request)
    request.inputs.clear()
    final_output = prepared.output
    transient = final_output.with_name(f".{final_output.stem}.{job.id}{final_output.suffix}")
    prepared = replace(prepared, output=transient) if isinstance(prepared, H3Request) else prepared.model_copy(update={"output": transient})
    profile, key = _profile(prepared), worker_key(request.model, prepared)
    stage: WorkerStage = "generation"
    committed = False

    def spawn() -> resource.ModelWorker:
        worker = resource.ModelWorker.start(
            key, profile, "api.video_generation.worker", (prepared, request.model, gpu.device, stage),
            name=f"video-generation:{stage}:{request.model}", reusable=False, label="Video-generation",
        )
        logger.info("Started video-generation worker model=%s stage=%s", request.model, stage)
        return worker

    def attempt(lease: resource.WorkerLease, worker: resource.ModelWorker, can_retry_oom: bool) -> bool:
        nonlocal stage, committed
        lease.set_state("loading")
        send_event(ProgressEvent(
            message="Starting video-generation worker…" if stage == "generation" else "Preparing MiniMax H3 decoder…",
            model=request.model, state="loading",
        ))
        while True:
            event: WorkerEvent = worker.receive(job, WORKER_EVENT_VALIDATOR)
            match event:
                case ProgressEvent():
                    lease.set_state(_STATE_MAP.get(event.state, "running"))
                    send_event(event)
                case WorkerCheckpointEvent():
                    job.check_cancelled()
                    stage = "decode"
                    lease.set_state("loading")
                    send_event(ProgressEvent(message="Preparing MiniMax H3 decoder…", model=request.model, state="loading"))
                case WorkerResultEvent():
                    job.check_cancelled()
                    if Path(event.output) != transient:
                        raise RuntimeError("Worker returned an unexpected output path")
                    os.replace(transient, final_output)
                    committed = True
                    with final_output.open("rb") as out:
                        size = os.fstat(out.fileno()).st_size
                        if size <= 0:
                            raise RuntimeError("Video generation produced an empty output")
                        lease.complete()
                        send_event(ProgressEvent(message="Transferring generated video…", model=request.model, state="streaming"))
                        send_event(OutputStartEvent(bytes=size))
                        while chunk := out.read(OUTPUT_CHUNK_BYTES):
                            job.check_cancelled()
                            send_event(OutputChunkEvent(data=chunk))
                    send_event(ResultEvent(result=event.result))
                    return False
                case ErrorEvent():
                    if can_retry_oom and event.code == gpu.OOM_CODE:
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


def _require_cuda() -> Response | None:
    if not gpu.device.startswith("cuda:"):
        return respond_error(HTTPStatus.SERVICE_UNAVAILABLE, "cuda_required", "Video generation requires a selected CUDA device")
    return None


async def handle_request(request: Request) -> Response:
    return await handle_msgpack_job(
        request, operation="video generation", max_bytes=513 * 1024 * 1024,
        label="Video-generation request", max_label="513 MiB",
        validator=GENERATION_REQUEST_VALIDATOR, thread_name="video-generation-request",
        run_job=lambda req, job, send: generate(job, req, send),
        precheck=_require_cuda, validate=validate_inputs,
        on_accepted=lambda client, req: server_logger.info("Accepted video-generation request from %s model=%s", client, req.model),
    )
