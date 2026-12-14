from collections.abc import Callable
import logging
import math
from pathlib import Path
from typing import cast

import env
from fastapi import Request
from fastapi.responses import Response
from safetensors import SafetensorError, safe_open

from api import gpu, handle_msgpack_job, resource
from api.media import raw_audio_bytes
from api.pneuma.protocol import (
    CONVERSION_REQUEST_VALIDATOR, ConversionRequest, ModelInfo, ModelMetadata,
    ProgressEvent, WORKER_EVENT_VALIDATOR, WorkerEvent, WorkerState,
)
from api.protocol import decode_event, encode_event

logger = logging.getLogger("shrimply.pneuma")
server_logger = logging.getLogger("shrimply.server")
MODEL_DIRECTORY = env.PNEUMA_MODEL_DIRECTORY
WEIGHT_EXTENSIONS = frozenset((".safetensors", ".pth"))
GIB = 1024**3
RAM_WORKSPACE = 512 * 1024**2 * 4
_INT_DTYPE_BYTES = {"BOOL": 1, "U8": 1, "I8": 1, "I16": 2, "U16": 2, "I32": 4, "U32": 4, "I64": 8, "U64": 8}


def _model_metadata(path: Path) -> ModelMetadata:
    if path.suffix != ".safetensors":
        return ModelMetadata()
    try:
        with safe_open(path, framework="pt", device="cpu") as ckpt:
            meta = ckpt.metadata() or {}
    except (OSError, SafetensorError) as exc:
        logger.warning("Could not read Pneuma model metadata path=%s: %s", path, exc)
        return ModelMetadata()
    return ModelMetadata(experiment_name=meta.get("experiment_name"), version=meta.get("version"), saved_at=meta.get("saved_at"))


def models() -> list[ModelInfo]:
    found: dict[str, ModelInfo] = {}
    try:
        entries = tuple(MODEL_DIRECTORY.iterdir()) if MODEL_DIRECTORY.is_dir() else ()
    except OSError as exc:
        logger.warning("Could not read Pneuma model directory path=%s: %s", MODEL_DIRECTORY, exc)
        entries = ()
    for path in sorted(
        (p for p in entries if p.is_file() and p.suffix in WEIGHT_EXTENSIONS and p.stem != "none"),
        key=lambda p: (p.stem, p.suffix != ".safetensors", p.name),
    ):
        found.setdefault(path.stem, ModelInfo(name=path.stem, metadata=_model_metadata(path)))
    return [*found.values(), ModelInfo(name="none")]


def _profile(model_id: str) -> resource.ResourceProfile:
    if model_id == "none":
        return resource.ResourceProfile(active_ram=RAM_WORKSPACE)
    path = MODEL_DIRECTORY / model_id
    if not path.suffix:
        st = path.with_suffix(".safetensors")
        path = st if st.is_file() else path.with_suffix(".pth")
    weight_bytes = 0
    if path.is_file():
        if path.suffix == ".safetensors":
            try:
                with safe_open(path, framework="pt", device="cpu") as ckpt:
                    weight_bytes = sum(
                        math.prod((t := ckpt.get_slice(n)).get_shape()) * _INT_DTYPE_BYTES.get(str(t.get_dtype()), 2)
                        for n in ckpt.keys()
                    )
            except (OSError, SafetensorError) as exc:
                raise ValueError(f"Could not inspect Pneuma model {path}: {exc}") from exc
        else:
            weight_bytes = path.stat().st_size
    return resource.ResourceProfile(resident_vram=weight_bytes + 2 * GIB, active_ram=RAM_WORKSPACE, active_vram=GIB)


def convert(
    request: ConversionRequest, job: resource.ManagedJob,
    send_event: Callable[[WorkerEvent | resource.QueuedEvent], None],
) -> None:
    payload = encode_event(request)
    loading_model = processing = False

    def on_progress(lease: resource.WorkerLease, event: ProgressEvent, sent: bool) -> bool:
        nonlocal loading_model, processing
        loading_model = loading_model or event.state == "loading"
        if sent and not processing and event.state == "converting" and (
            request.model == "none" or (loading_model and event.message.startswith("Extracted F0 with "))
        ):
            lease.set_state("running")
            processing = True
        return sent

    resource.run_worker_job(
        job, resource.WorkerKey("pneuma", request.model), _profile(request.model),
        "api.pneuma.worker", (gpu.device,),
        name=f"pneuma:{request.model}", label="Pneuma", model_id=request.model,
        payload_fn=lambda: payload, decode=lambda data: decode_event(WORKER_EVENT_VALIDATOR, data),
        make_progress=lambda msg, state: ProgressEvent(message=msg, model=request.model, state=cast(WorkerState, state)),
        send_event=send_event, job_logger=logger, on_progress=on_progress,
    )


async def handle_request(request: Request) -> Response:
    return await handle_msgpack_job(
        request, operation="Pneuma conversion", max_bytes=65 * 1024 * 1024,
        label="Pneuma request", max_label="65 MiB", validator=CONVERSION_REQUEST_VALIDATOR,
        thread_name="pneuma-request", run_job=convert,
        on_accepted=lambda client, req: server_logger.info(
            "Accepted Pneuma request from %s model=%s audio_bytes=%d", client, req.model, len(raw_audio_bytes(req.audio))
        ),
    )
