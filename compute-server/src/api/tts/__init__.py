from collections.abc import Callable
from dataclasses import dataclass
import logging
from typing import cast

from fastapi import Request
from fastapi.responses import Response
import torch

from api import gpu, handle_msgpack_job, resource
from api.protocol import encode_event
from api.tts.protocol import (
    ModelId, ProgressEvent, SYNTHESIS_REQUEST_VALIDATOR, SynthesisRequest,
    WORKER_EVENT_VALIDATOR, WorkerEvent, WorkerState,
)
from api.tts.requests import parse_request, request_precision, request_text

logger = logging.getLogger("shrimply.tts")
server_logger = logging.getLogger("shrimply.server")
GIB = 1024**3
_QWEN_TOK_PARAMS = 170_557_441


@dataclass(frozen=True, slots=True)
class ModelResources:
    parameters: int
    vram_workspace: int
    ram_workspace: int = 2 * GIB
    cuda_ram_parameters: int = 0
    reduced_precision_parameters: int | None = None
    cuda_ram_bytes_per_parameter: int | None = None


_MODELS: dict[ModelId, ModelResources] = {
    "Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice": ModelResources(905_788_672 + _QWEN_TOK_PARAMS, GIB),
    "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice": ModelResources(1_916_676_352 + _QWEN_TOK_PARAMS, 2 * GIB),
    "Qwen/Qwen3-TTS-12Hz-0.6B-Base": ModelResources(914_643_008 + _QWEN_TOK_PARAMS, GIB),
    "Qwen/Qwen3-TTS-12Hz-1.7B-Base": ModelResources(1_928_677_440 + _QWEN_TOK_PARAMS, 2 * GIB),
    "Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign": ModelResources(1_916_676_352 + _QWEN_TOK_PARAMS, 2 * GIB),
    "IndexTeam/IndexTTS-2": ModelResources(2_550_000_000, 2 * GIB, 3 * GIB, 580_493_120),
    "IndexTeam/IndexTTS-2.5": ModelResources(2_503_000_000, 2 * GIB, 3 * GIB, 580_493_120, 812_289_460 + 596_049_920, 4),
}


def _profile(model_id: ModelId, dtype: torch.dtype, cuda: bool) -> resource.ResourceProfile:
    m = _MODELS[model_id]
    bpp = dtype.itemsize
    reduced = m.reduced_precision_parameters or m.parameters
    weight_bytes = reduced * bpp + (m.parameters - reduced) * 4
    ram_bpp = m.cuda_ram_bytes_per_parameter if m.cuda_ram_bytes_per_parameter is not None else bpp
    return resource.ResourceProfile(
        resident_ram=m.cuda_ram_parameters * ram_bpp if cuda else 0,
        resident_vram=weight_bytes, active_ram=m.ram_workspace, active_vram=m.vram_workspace,
    )


def synthesize(
    request: SynthesisRequest, job: resource.ManagedJob,
    send_event: Callable[[WorkerEvent | resource.QueuedEvent], None],
) -> None:
    precision = request_precision(request)
    is_yukkuri = request.model == "shrimply/open-yukkuri"
    profile = (
        resource.ResourceProfile(resident_ram=64 * 1024**2, active_ram=64 * 1024**2)
        if is_yukkuri
        else _profile(request.model, gpu.inference_dtype(gpu.device, precision), gpu.device.startswith("cuda:"))
    )
    payload = encode_event(request)
    worker_cfg = () if is_yukkuri else (("precision", precision),)
    resource.run_worker_job(
        job, resource.WorkerKey("tts", request.model, worker_cfg),
        profile,
        "api.tts.worker", (request.model, gpu.device, precision),
        name=f"tts:{request.model}", label="Text-to-speech", model_id=request.model,
        payload_fn=lambda: payload, validator=WORKER_EVENT_VALIDATOR,
        make_progress=lambda msg, state: ProgressEvent(message=msg, model=request.model, state=cast(WorkerState, state)),
        send_event=send_event, job_logger=logger,
    )


async def handle_request(request: Request) -> Response:
    return await handle_msgpack_job(
        request, operation="text-to-speech", max_bytes=65 * 1024 * 1024,
        label="Speech request", max_label="65 MiB", validator=SYNTHESIS_REQUEST_VALIDATOR,
        thread_name="tts-request", run_job=synthesize,
        validate=lambda req: (parse_request(req), None)[1],
        on_accepted=lambda client, req: server_logger.info(
            "Accepted text-to-speech request from %s model=%s text_length=%d", client, req.model, len(request_text(req))
        ),
    )
